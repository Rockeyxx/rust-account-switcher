//! The named pipe through which a new copy reaches the running one. Whoever creates it holds the
//! place of the running copy.

use std::{ffi::c_void, sync::Arc, thread, time::Duration};

use raswitcher_core::error::{Error, Result};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_PIPE_BUSY,
            ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, LocalFree,
            WAIT_OBJECT_0,
        },
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
            OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT,
            WriteFile,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe,
                GetNamedPipeServerProcessId, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_TYPE_MESSAGE, PIPE_WAIT, WaitNamedPipeW,
            },
            Threading::{
                CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
    core::PCWSTR,
};

use super::failed;
use crate::{copies::Copies, start::Message};

/// How long the other side may take for one step. Nobody types here, so a longer pause means that
/// it hangs.
const PATIENCE: Duration = Duration::from_secs(3);
/// The pause after an error of the pipe.
const REST: Duration = Duration::from_millis(500);
const TAKEN: &[u8] = b"ok";

/// The pipe of one Windows user.
pub struct Pipe {
    name: Vec<u16>,
    access: Vec<u16>,
}

impl Pipe {
    /// `user` is the ID of the Windows user, such as `S-1-5-21-…`.
    pub fn of(user: &str) -> Self {
        Self::named(&format!("RASwitcher-{user}"), user)
    }

    fn named(name: &str, user: &str) -> Self {
        Self {
            name: wide(&format!(r"\\.\pipe\{name}")),
            // Only this user may open the pipe. The label lets a normal copy write to one with
            // administrator rights, and keeps out the programs that run with less than normal
            // rights, such as the pages of a browser.
            access: wide(&format!("D:P(A;;GA;;;{user})S:(ML;;NW;;;ME)")),
        }
    }

    fn create(&self) -> Result<Handle> {
        let access = Access::of(&self.access)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: access.0.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: the name and the access rights live until after the call, and the handle is ours.
        let pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(self.name.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                Message::LONGEST as u32,
                Message::LONGEST as u32,
                0,
                Some(&attributes),
            )
        };
        if pipe.is_invalid() {
            return Err(failed("CreateNamedPipe")(
                windows::core::Error::from_thread(),
            ));
        }
        Ok(Handle(pipe))
    }

    fn open(&self) -> Result<Handle> {
        let name = PCWSTR(self.name.as_ptr());
        // SAFETY: the name lives until after the calls, and the handle is ours.
        let pipe = unsafe {
            // Another copy may be talking at the moment. If this fails, so does the next call.
            let _ = WaitNamedPipeW(name, PATIENCE.as_millis() as u32);
            CreateFileW(
                name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                // The other side learns nothing about this copy and cannot act in its name.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
                None,
            )
        };
        Ok(Handle(pipe.map_err(failed("CreateFile"))?))
    }
}

impl Copies for Pipe {
    type Place = Held;

    fn wait_for_end(&self, process: u32, at_most: Duration) -> Result<bool> {
        raswitcher_core::os::windows::wait_for_end(process, at_most)
    }

    fn take(&self) -> Result<Option<Held>> {
        match self.create() {
            Ok(pipe) => Ok(Some(Held(pipe))),
            Err(Error::System { source, .. })
                if [ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY]
                    .iter()
                    .any(|taken| source.raw_os_error() == Some(taken.0 as i32)) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn tell(&self, message: &Message) -> Result<()> {
        let pipe = self.open()?;
        let mut server = 0;
        // SAFETY: the pipe is open, and the function writes one number.
        // The window of the other copy may come to the front, because the user has just started this
        // one. It would only blink in the taskbar otherwise.
        unsafe {
            if GetNamedPipeServerProcessId(pipe.0, &mut server).is_ok() {
                let _ = AllowSetForegroundWindow(server);
            }
        }
        let talk = Line {
            pipe: &pipe,
            stop: None,
        };
        talk.write(&message.to_bytes())?;
        let mut answer = [0; TAKEN.len()];
        let read = talk.read(&mut answer)?;
        if &answer[..read] == TAKEN {
            Ok(())
        } else {
            Err(Error::unexpected("the other copy did not take the message"))
        }
    }
}

/// The place of the running copy. A new one can already write, and gets its answer as soon as
/// somebody listens.
pub struct Held(Handle);

impl Held {
    /// Calls `heard` for each message, on a thread of its own. It says whether the app has done what
    /// was asked. If not, the new copy tries to take the place.
    pub fn listen(self, heard: impl Fn(Message) -> bool + Send + 'static) -> Result<Listening> {
        let stop = Arc::new(Handle::event()?);
        let stopped = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            // After an error, such as a copy that was ended while it was connecting, there is a
            // short rest. The place must stay taken as long as the app runs.
            while !stopped.is_set_within(Duration::ZERO) {
                if hear(&self.0, &stopped, &heard).is_err() {
                    stopped.is_set_within(REST);
                }
            }
        });
        Ok(Listening {
            stop,
            thread: Some(thread),
        })
    }
}

/// Gives the place back when it is dropped.
pub struct Listening {
    stop: Arc<Handle>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        // SAFETY: the event is open as long as `stop` lives.
        let _ = unsafe { SetEvent(self.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Waits for one new copy and listens to it.
fn hear(pipe: &Handle, stop: &Handle, heard: &impl Fn(Message) -> bool) -> Result<()> {
    let line = Line {
        pipe,
        stop: Some(stop),
    };
    let connected = line.connect();
    if connected.is_ok() {
        let _ = answer(&line, heard);
    }
    // Also after an error, because the pipe takes the next copy only then.
    // SAFETY: the pipe is open.
    let free = unsafe { DisconnectNamedPipe(pipe.0) };
    connected.and(free.map_err(failed("DisconnectNamedPipe")))
}

fn answer(line: &Line<'_>, heard: &impl Fn(Message) -> bool) -> Result<()> {
    let mut bytes = [0; Message::LONGEST];
    // A longer message is an error here.
    let read = line.read(&mut bytes)?;
    if Message::of(&bytes[..read]).is_some_and(heard) {
        line.write(TAKEN)?;
        // Ending the connection would throw away an answer that is not read yet. The other side
        // closes it, and that ends this call.
        line.read(&mut bytes)?;
    }
    Ok(())
}

/// One side of a connection.
struct Line<'a> {
    pipe: &'a Handle,
    stop: Option<&'a Handle>,
}

impl Line<'_> {
    fn connect(&self) -> Result<()> {
        // SAFETY: `finish` keeps the note until the call is over.
        let connected = self.finish("ConnectNamedPipe", None, |note| unsafe {
            ConnectNamedPipe(self.pipe.0, Some(note))
        });
        match connected {
            // It was faster than this call.
            Err(Error::System { source, .. })
                if source.raw_os_error() == Some(ERROR_PIPE_CONNECTED.0 as i32) =>
            {
                Ok(())
            }
            other => other.map(|_| ()),
        }
    }

    fn read(&self, bytes: &mut [u8]) -> Result<usize> {
        // SAFETY: `finish` returns only after Windows has stopped writing into `bytes`.
        self.finish("ReadFile", Some(PATIENCE), |note| unsafe {
            ReadFile(self.pipe.0, Some(bytes), None, Some(note))
        })
    }

    fn write(&self, bytes: &[u8]) -> Result<usize> {
        // SAFETY: `finish` returns only after Windows has stopped reading from `bytes`.
        self.finish("WriteFile", Some(PATIENCE), |note| unsafe {
            WriteFile(self.pipe.0, Some(bytes), None, Some(note))
        })
    }

    /// Begins a call and waits until it is over, until the time is up or until the app ends. In
    /// every case Windows is done with the note and the bytes of the call afterwards.
    fn finish(
        &self,
        tried: &'static str,
        at_most: Option<Duration>,
        begin: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> Result<usize> {
        let over = Handle::event()?;
        let mut note = OVERLAPPED {
            hEvent: over.0,
            ..OVERLAPPED::default()
        };
        let note = &raw mut note;
        match begin(note) {
            Err(error) if error.code() != ERROR_IO_PENDING.to_hresult() => {
                return Err(failed(tried)(error));
            }
            _ => {}
        }
        // Nothing may fail between `begin` and the end of the call, so this needs no memory.
        let both = [over.0, self.stop.map_or(over.0, |stop| stop.0)];
        let events = &both[..1 + usize::from(self.stop.is_some())];
        let limit = at_most.map_or(INFINITE, |time| time.as_millis() as u32);
        let mut moved = 0;
        // SAFETY: the events and the pipe are open, and the note lives until the last call has
        // waited for the end.
        unsafe {
            if WaitForMultipleObjects(events, false, limit) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.pipe.0, Some(note));
            }
            GetOverlappedResult(self.pipe.0, note, &mut moved, true)
        }
        .map_err(failed(tried))?;
        Ok(moved as usize)
    }
}

/// Closes the handle when it is dropped.
struct Handle(HANDLE);

// SAFETY: a handle is a number that counts for the whole process, not for one thread.
unsafe impl Send for Handle {}
// SAFETY: the functions of Windows that get this handle may be called by several threads.
unsafe impl Sync for Handle {}

impl Handle {
    /// An event that stays on once it is set.
    fn event() -> Result<Self> {
        // SAFETY: there is nothing to keep alive, and the handle is ours.
        let event = unsafe { CreateEventW(None, true, false, None) };
        event.map(Self).map_err(failed("CreateEvent"))
    }

    /// Whether this event is on, or comes on in this time.
    fn is_set_within(&self, time: Duration) -> bool {
        // SAFETY: the event is open.
        unsafe { WaitForSingleObject(self.0, time.as_millis() as u32) == WAIT_OBJECT_0 }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened for this value, and nobody else closes it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Access rights that Windows has read from a text.
struct Access(PSECURITY_DESCRIPTOR);

impl Access {
    fn of(text: &[u16]) -> Result<Self> {
        let mut rights = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text ends with a zero, and the function writes one pointer.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut rights,
                None,
            )
        }
        .map_err(failed("ConvertStringSecurityDescriptor"))?;
        Ok(Self(rights))
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        let rights: *mut c_void = self.0.0;
        // SAFETY: Windows has made these rights for this value, and nobody else frees them.
        unsafe { LocalFree(Some(HLOCAL(rights))) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicU32, Ordering},
            mpsc,
        },
        time::Instant,
    };

    use super::*;

    /// A pipe that no running app has. Everybody may open it, because only the Windows layer of core
    /// knows the ID of the user.
    fn pipe() -> Pipe {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        Pipe::named(
            &format!("RASwitcher-test-{}-{number}", std::process::id()),
            "WD",
        )
    }

    fn listen(pipe: &Pipe) -> (Listening, mpsc::Receiver<Message>) {
        let (sender, heard) = mpsc::channel();
        let place = pipe.take().unwrap().expect("nobody has the place");
        let listening = place.listen(move |message| sender.send(message).is_ok());
        (listening.unwrap(), heard)
    }

    /// Sends any bytes, as a strange program would.
    fn send(pipe: &Pipe, bytes: &[u8]) -> Result<usize> {
        let line = pipe.open()?;
        let line = Line {
            pipe: &line,
            stop: None,
        };
        line.write(bytes)?;
        line.read(&mut [0; 8])
    }

    #[test]
    fn only_one_copy_gets_the_place_until_it_gives_it_back() {
        let pipe = pipe();
        let place = pipe.take().unwrap();
        assert!(place.is_some());
        assert!(pipe.take().unwrap().is_none());
        drop(place);
        let (listening, _heard) = listen(&pipe);
        assert!(pipe.take().unwrap().is_none());
        drop(listening);
        assert!(pipe.take().unwrap().is_some());
    }

    #[test]
    fn the_four_messages_arrive_in_order() {
        let pipe = pipe();
        let (_listening, heard) = listen(&pipe);
        let messages = [
            Message::Show,
            Message::Daily,
            Message::Renew("a".repeat(64)),
            Message::Quit,
        ];
        for message in &messages {
            pipe.tell(message).unwrap();
        }
        assert!(heard.try_iter().eq(messages));
    }

    #[test]
    fn a_message_waits_until_somebody_listens() {
        let pipe = &pipe();
        let place = pipe.take().unwrap().unwrap();
        thread::scope(|scope| {
            let told = scope.spawn(|| pipe.tell(&Message::Show));
            thread::sleep(Duration::from_millis(300));
            let _listening = place.listen(|message| message == Message::Show).unwrap();
            told.join().unwrap().unwrap();
        });
    }

    #[test]
    fn a_bad_message_is_ignored_and_the_next_one_arrives() {
        let pipe = pipe();
        let (_listening, heard) = listen(&pipe);
        for bytes in [&b"switch"[..], b"show\0", &[b'a'; 71], &[0xff; 5000]] {
            assert!(send(&pipe, bytes).is_err(), "{} bytes", bytes.len());
        }
        // Somebody who only looks whether the pipe is there.
        drop(pipe.open().unwrap());
        pipe.tell(&Message::Quit).unwrap();
        assert!(heard.try_iter().eq([Message::Quit]));
    }

    #[test]
    fn a_copy_that_leaves_at_once_does_not_free_the_place() {
        let pipe = pipe();
        let (_listening, heard) = listen(&pipe);
        for _ in 0..20 {
            // It may also find the pipe busy.
            drop(pipe.open());
        }
        assert!(pipe.take().unwrap().is_none());
        pipe.tell(&Message::Show).unwrap();
        assert_eq!(heard.recv().unwrap(), Message::Show);
    }

    #[test]
    fn a_silent_program_does_not_block_the_pipe() {
        let pipe = pipe();
        let (listening, _heard) = listen(&pipe);
        let silent = pipe.open().unwrap();
        pipe.tell(&Message::Show)
            .or_else(|_| pipe.tell(&Message::Show))
            .unwrap();
        // The app can end at any time as well.
        let _silent = (silent, pipe.open().unwrap());
        let before = Instant::now();
        drop(listening);
        assert!(before.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_message_that_the_app_cannot_do_is_an_error() {
        let pipe = pipe();
        let place = pipe.take().unwrap().unwrap();
        let _listening = place.listen(|_| false).unwrap();
        assert!(pipe.tell(&Message::Show).is_err());
    }

    #[test]
    fn nobody_answers_without_a_running_copy() {
        assert!(pipe().tell(&Message::Quit).is_err());
    }
}
