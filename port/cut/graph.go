package main

import (
	"fmt"
	"go/ast"
	"go/token"
	"go/types"
	"maps"
	"path/filepath"
	"slices"
	"sort"
	"strings"
)

// decl is a function, or one line of a group of types, variables or constants.
type decl struct {
	file     string
	from, to int
	line     int
	name     string
	fn       bool
	test     bool
	origin   origin
	systems  map[string]bool
	uses     map[*decl]bool

	kept     bool // in keep.txt, a stand-in or a door
	unusable bool // it is a removed function, or it needs one
	reached  bool
	withType bool // a method that stays whenever its type does
}

type graph struct {
	src   *source
	files map[string][]*decl // sorted by place
}

func newGraph(src *source, builds []*build) *graph {
	g := &graph{src: src, files: map[string][]*decl{}}
	for _, b := range builds {
		seen := map[string]bool{}
		b.eachFile(func(file string, _ *types.Info, syntax *ast.File) {
			if !seen[file] {
				seen[file] = true
				g.addFile(b, file, syntax)
			}
		})
	}
	for _, b := range builds {
		b.eachFile(func(file string, info *types.Info, syntax *ast.File) {
			g.addUses(b, info, syntax)
			g.addMethods(b, syntax)
		})
	}
	return g
}

func (b *build) eachFile(do func(file string, info *types.Info, syntax *ast.File)) {
	for _, p := range b.packages {
		for _, syntax := range p.Syntax {
			file := b.fset.Position(syntax.Package).Filename
			// Go makes the main function of a test program itself, in a file outside of TcNo.
			if filepath.Ext(file) == ".go" {
				do(file, p.TypesInfo, syntax)
			}
		}
	}
}

func (g *graph) addFile(b *build, file string, syntax *ast.File) {
	known := map[int]*decl{}
	for _, d := range g.files[file] {
		known[d.from] = d
	}
	add := func(node ast.Node, doc *ast.CommentGroup, name string, fn bool) {
		from, to := span(b.fset, node, doc)
		d := known[from]
		if d == nil {
			d = &decl{
				file: file, from: from, to: to, line: b.fset.Position(node.Pos()).Line, name: name, fn: fn,
				test: strings.HasSuffix(file, "_test.go"), origin: g.src.origins[file],
				systems: map[string]bool{}, uses: map[*decl]bool{},
			}
			g.files[file] = append(g.files[file], d)
		}
		d.systems[b.system.goos] = true
	}
	for _, node := range syntax.Decls {
		switch node := node.(type) {
		case *ast.FuncDecl:
			add(node, node.Doc, funcKey(node), true)
		case *ast.GenDecl:
			if node.Tok == token.IMPORT {
				continue
			}
			// The lines of a constant group count up with iota, and a single line has no brackets.
			if node.Tok == token.CONST || !node.Lparen.IsValid() {
				add(node, node.Doc, specName(node.Specs), false)
				continue
			}
			for _, spec := range node.Specs {
				add(spec, specDoc(spec), specName([]ast.Spec{spec}), false)
			}
		}
	}
	slices.SortFunc(g.files[file], func(a, b *decl) int { return a.from - b.from })
}

func specName(specs []ast.Spec) string {
	if len(specs) == 0 {
		return ""
	}
	switch spec := specs[0].(type) {
	case *ast.TypeSpec:
		return spec.Name.Name
	case *ast.ValueSpec:
		return spec.Names[0].Name
	}
	return ""
}

func specDoc(spec ast.Spec) *ast.CommentGroup {
	switch spec := spec.(type) {
	case *ast.TypeSpec:
		return spec.Doc
	case *ast.ValueSpec:
		return spec.Doc
	}
	return nil
}

// at finds the declaration that contains a place in a file.
func (g *graph) at(file string, offset int) *decl {
	all := g.files[file]
	i := sort.Search(len(all), func(i int) bool { return all[i].to > offset })
	if i < len(all) && all[i].from <= offset {
		return all[i]
	}
	return nil
}

func (g *graph) addUses(b *build, info *types.Info, syntax *ast.File) {
	file := b.fset.Position(syntax.Package).Filename
	ast.Inspect(syntax, func(node ast.Node) bool {
		id, ok := node.(*ast.Ident)
		if !ok {
			return true
		}
		used := info.Uses[id]
		if used == nil {
			return true
		}
		switch generic := used.(type) {
		case *types.Func:
			used = generic.Origin()
		case *types.Var:
			used = generic.Origin()
		}
		user := g.at(file, b.fset.Position(id.Pos()).Offset)
		place := b.fset.Position(used.Pos())
		target := g.at(place.Filename, place.Offset)
		if user != nil && target != nil && user != target {
			user.uses[target] = true
		}
		return true
	})
}

// calledByGo are methods that Go's own library looks for. Without them a program still builds, but
// it does something else.
var calledByGo = []string{
	"Error", "Is", "As", "Unwrap", "String", "Format", "GoString", "LogValue",
	"MarshalJSON", "UnmarshalJSON", "MarshalText", "UnmarshalText",
}

// addMethods lets a type keep the methods that nobody calls by name. For a type of a test these are
// all of them, because an interface may need them.
func (g *graph) addMethods(b *build, syntax *ast.File) {
	for _, node := range syntax.Decls {
		fn, ok := node.(*ast.FuncDecl)
		if !ok || fn.Recv == nil {
			continue
		}
		file := b.fset.Position(fn.Pos()).Filename
		method := g.at(file, b.fset.Position(fn.Pos()).Offset)
		owner, name, _ := strings.Cut(method.name, ".")
		if !method.test && !slices.Contains(calledByGo, name) {
			continue
		}
		for used := range method.uses {
			if !used.fn && used.name == owner {
				used.uses[method] = true
				method.withType = true
			}
		}
	}
}

func (g *graph) each(do func(*decl)) {
	for _, file := range slices.Sorted(maps.Keys(g.files)) {
		for _, d := range g.files[file] {
			do(d)
		}
	}
}

// markKept finds the functions of keep.txt, and everything that cannot stay without a removed one.
func (g *graph) markKept(keep keepList) error {
	found := 0
	g.each(func(d *decl) {
		name, listed := keep[fmt.Sprintf("%s:%d", filepath.ToSlash(g.inside(d.file)), d.line)]
		_, plain, isMethod := strings.Cut(d.name, ".")
		if !isMethod {
			plain = d.name
		}
		if d.fn && listed && name == plain {
			d.kept = true
			found++
		}
		if d.origin != fromTcNo {
			d.kept = true
		}
	})
	if found != len(keep) {
		return fmt.Errorf("only %d of the %d functions of keep.txt are in TcNo", found, len(keep))
	}

	// What a door written by hand calls may stay as well, for example `ResetForTest`.
	forDoors := map[*decl]bool{}
	g.each(func(d *decl) {
		if d.origin == fromDoor {
			follow(d, forDoors)
		}
	})
	g.each(func(d *decl) {
		// TcNo's other version of a function, for systems without Windows, is in no list.
		otherSystem := !d.systems["windows"]
		d.unusable = d.fn && !d.kept && !d.test && !otherSystem && !d.withType && !forDoors[d]
	})
	g.spread()
	return nil
}

func follow(d *decl, seen map[*decl]bool) {
	if seen[d] {
		return
	}
	seen[d] = true
	for used := range d.uses {
		follow(used, seen)
	}
}

// spread marks everything that needs something unusable.
func (g *graph) spread() {
	for changed := true; changed; {
		changed = false
		g.each(func(d *decl) {
			if d.unusable || d.kept {
				return
			}
			for used := range d.uses {
				if used.unusable {
					d.unusable, changed = true, true
					return
				}
			}
		})
	}
}

// missing lists what kept functions need although it is removed.
func (g *graph) missing() []string {
	users := map[*decl][]string{}
	g.each(func(d *decl) {
		if !d.kept {
			return
		}
		for used := range d.uses {
			if used.unusable {
				users[used] = append(users[used], d.name)
			}
		}
	})
	var lines []string
	for d, names := range users {
		slices.Sort(names)
		line := fmt.Sprintf("%s, for %s", g.describe(d), strings.Join(names, ", "))
		for used := range d.uses {
			if !d.fn && used.unusable {
				line += "\n      it needs " + g.describe(used)
			}
		}
		lines = append(lines, line)
	}
	slices.Sort(lines)
	return lines
}

func (g *graph) describe(d *decl) string {
	return fmt.Sprintf("%s:%d %s", g.inside(d.file), d.line, d.name)
}

type testCount struct{ kept, removed, listed int }

func (d *decl) isTest() bool {
	if !d.fn || !d.test {
		return false
	}
	// Benchmarks check nothing, and one of them does not build for Linux.
	return strings.HasPrefix(d.name, "Test")
}

// chooseTests keeps the tests that need no removed function, without those of tests.txt.
func (g *graph) chooseTests(leftOut map[string]bool) (testCount, error) {
	count := testCount{listed: len(leftOut)}
	g.each(func(d *decl) {
		if !d.isTest() {
			return
		}
		name := filepath.ToSlash(filepath.Dir(g.inside(d.file))) + "." + d.name
		switch {
		case d.unusable:
			count.removed++
		case leftOut[name]:
			delete(leftOut, name)
		default:
			d.kept = true
			count.kept++
		}
	})
	if len(leftOut) > 0 {
		return count, fmt.Errorf("tests.txt names tests that are not in the cut copy: %v", slices.Sorted(maps.Keys(leftOut)))
	}
	return count, nil
}

// reach marks everything that the kept functions and tests use.
func (g *graph) reach() {
	seen := map[*decl]bool{}
	g.each(func(d *decl) {
		if d.kept {
			follow(d, seen)
		}
	})
	for d := range seen {
		d.reached = true
	}
}

func (g *graph) onlyLinux() int {
	count := 0
	g.each(func(d *decl) {
		if d.reached && d.fn && !d.test && !d.systems["windows"] {
			count++
		}
	})
	return count
}
