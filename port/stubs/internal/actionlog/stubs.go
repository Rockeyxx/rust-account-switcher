package actionlog

func BeginSwitch(string, string) *SwitchAttempt { return &SwitchAttempt{} }

func Record(string, string, string, error) {}

func (a *SwitchAttempt) Account(...string) {}

func (a *SwitchAttempt) Finish(string, error) {}

func (a *SwitchAttempt) Next(string) {}

func (a *SwitchAttempt) Note(map[string]any) {}

func (a *SwitchAttempt) Warning(string, error) {}
