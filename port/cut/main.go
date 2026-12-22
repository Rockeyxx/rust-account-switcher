// Cuts TcNo down to the functions that RASwitcher ports.
//
//	cut <TcNo> <port folder> <new folder>
//
// The new folder gets the functions of keep.txt, the stand-ins of stubs/, a public door for each
// private function, and TcNo's tests that need nothing else. TcNo's folder is only read.
package main

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
)

const module = "TcNo-Acc-Switcher"

func main() {
	if len(os.Args) != 4 {
		fmt.Fprintln(os.Stderr, "usage: cut <TcNo> <port folder> <new folder>")
		os.Exit(2)
	}
	if err := run(os.Args[1], os.Args[2], os.Args[3]); err != nil {
		fmt.Fprintln(os.Stderr, "cut:", err)
		os.Exit(1)
	}
}

func run(tcno, port, out string) error {
	tcno, err := filepath.Abs(tcno)
	if err != nil {
		return err
	}
	keep, err := readKeep(filepath.Join(port, "keep.txt"))
	if err != nil {
		return err
	}
	src := newSource(tcno)
	if err := src.addStandIns(filepath.Join(port, "stubs"), filepath.Join(port, "stubs.txt")); err != nil {
		return err
	}
	if err := src.addFolder(filepath.Join(port, "doors"), fromDoor); err != nil {
		return err
	}

	builds := make([]*build, len(systems))
	errs := make([]error, len(systems))
	var wait sync.WaitGroup
	for i, system := range systems {
		wait.Go(func() { builds[i], errs[i] = src.load(system, keep.packages()) })
	}
	wait.Wait()
	if err := errors.Join(errs...); err != nil {
		return err
	}

	g := newGraph(src, builds)
	if err := g.markKept(keep); err != nil {
		return err
	}
	if missing := g.missing(); len(missing) > 0 {
		return fmt.Errorf("kept functions need these, but they are neither in keep.txt nor in stubs/:\n  %s",
			strings.Join(missing, "\n  "))
	}
	leftOut, err := readNames(filepath.Join(port, "tests.txt"))
	if err != nil {
		return err
	}
	tests, err := g.chooseTests(leftOut)
	if err != nil {
		return err
	}
	g.reach()
	doors, err := write(g, builds, out)
	if err != nil {
		return err
	}

	fmt.Printf("functions of keep.txt: %d, stand-ins: %d, TcNo's versions for Linux: %d, doors made: %d\n",
		len(keep), src.standIns, g.onlyLinux(), doors)
	fmt.Printf("tests of TcNo: %d kept, %d removed because they need a removed function, %d because of tests.txt\n",
		tests.kept, tests.removed, tests.listed)
	return nil
}

// keepList maps the place of a function, such as "internal/paths/paths.go:73", to its name.
type keepList map[string]string

func readKeep(file string) (keepList, error) {
	text, err := os.ReadFile(file)
	if err != nil {
		return nil, err
	}
	keep := keepList{}
	for line := range strings.Lines(string(text)) {
		fields := strings.Split(strings.TrimSpace(line), "\t")
		if strings.HasPrefix(line, "#") || len(fields) < 5 {
			continue
		}
		keep[fields[0]+":"+fields[1]] = fields[2]
	}
	return keep, nil
}

func (k keepList) packages() []string {
	var all []string
	for place := range k {
		file, _, _ := strings.Cut(place, ":")
		all = append(all, "./"+filepath.ToSlash(filepath.Dir(file)))
	}
	slices.Sort(all)
	return slices.Compact(all)
}

// readNames reads the first column of a list.
func readNames(file string) (map[string]bool, error) {
	text, err := os.ReadFile(file)
	if err != nil {
		return nil, err
	}
	names := map[string]bool{}
	for line := range strings.Lines(string(text)) {
		if name, _, found := strings.Cut(line, "\t"); found && !strings.HasPrefix(line, "#") {
			names[name] = true
		}
	}
	return names, nil
}
