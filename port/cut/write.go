package main

import (
	"bytes"
	"fmt"
	"go/ast"
	"go/format"
	"go/parser"
	"go/token"
	"go/types"
	"os"
	"path"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
)

// write makes the new folder. It fails if the folder exists, so that nothing old stays in it.
func write(g *graph, builds []*build, out string) (doors int, err error) {
	if err := os.Mkdir(out, 0o755); err != nil {
		return 0, err
	}
	names := packageNames(builds)
	written := map[string]bool{} // folders of packages
	for file, decls := range g.files {
		if !slices.ContainsFunc(decls, func(d *decl) bool { return d.reached }) {
			continue
		}
		text, err := g.shorten(file, names)
		if err != nil {
			return 0, fmt.Errorf("%s: %w", file, err)
		}
		if err := writeFile(out, g.inside(file), text); err != nil {
			return 0, err
		}
		written[filepath.Dir(g.inside(file))] = true
	}
	for dir := range written {
		data := filepath.Join(g.src.root, dir, "testdata")
		if _, err := os.Stat(data); err != nil {
			continue
		}
		if err := os.CopyFS(filepath.Join(out, dir, "testdata"), os.DirFS(data)); err != nil {
			return 0, err
		}
	}
	// The stand-in for LoadPlatformsJSON has the catalog built in, and a test reads it at the root.
	for _, to := range []string{"go.mod", "go.sum", "LICENSE", "Platforms.json", "internal/platform/Platforms.json"} {
		text, err := os.ReadFile(filepath.Join(g.src.root, filepath.Base(to)))
		if err != nil {
			return 0, err
		}
		if err := writeFile(out, to, text); err != nil {
			return 0, err
		}
	}
	return g.writeDoors(builds, out)
}

func (g *graph) inside(file string) string {
	inside, err := filepath.Rel(g.src.root, file)
	if err != nil {
		panic(err) // every file was found below the root
	}
	return inside
}

func writeFile(out, inside string, text []byte) error {
	file := filepath.Join(out, inside)
	if err := os.MkdirAll(filepath.Dir(file), 0o755); err != nil {
		return err
	}
	return os.WriteFile(file, text, 0o644)
}

// packageNames maps the path of an import to the name that its functions are called with.
func packageNames(builds []*build) map[string]string {
	names := map[string]string{}
	for _, b := range builds {
		for _, p := range b.packages {
			for path, imported := range p.Imports {
				// Some packages, such as golang.org/x/sys/windows, are empty on the other system.
				if imported.Name != "" {
					names[path] = imported.Name
				}
			}
		}
	}
	return names
}

// shorten takes away what is not reached, and the imports that nothing uses any more.
func (g *graph) shorten(file string, names map[string]string) ([]byte, error) {
	text, err := g.src.read(file)
	if err != nil {
		return nil, err
	}
	fset := token.NewFileSet()
	parsed, err := parser.ParseFile(fset, file, text, parser.ParseComments)
	if err != nil {
		return nil, err
	}
	var remove [][2]int
	drop := func(node ast.Node, doc *ast.CommentGroup) {
		from, to := span(fset, node, doc)
		remove = append(remove, [2]int{from, to})
	}
	stays := func(node ast.Node) bool {
		d := g.at(file, fset.Position(node.Pos()).Offset)
		return d != nil && d.reached
	}
	for _, node := range parsed.Decls {
		switch node := node.(type) {
		case *ast.FuncDecl:
			if !stays(node) {
				drop(node, node.Doc)
			}
		case *ast.GenDecl:
			if node.Tok == token.IMPORT {
				continue
			}
			left := slices.ContainsFunc(node.Specs, func(s ast.Spec) bool { return stays(s) })
			if !left {
				drop(node, node.Doc)
				continue
			}
			for _, spec := range node.Specs {
				if !stays(spec) {
					drop(spec, specDoc(spec))
				}
			}
		}
	}
	shorter := without(text, remove)
	if shorter, err = withoutImports(file, shorter, names); err != nil {
		return nil, err
	}
	return format.Source(shorter)
}

func without(text []byte, remove [][2]int) []byte {
	slices.SortFunc(remove, func(a, b [2]int) int { return a[0] - b[0] })
	var left []byte
	at := 0
	for _, r := range remove {
		left = append(left, text[at:r[0]]...)
		at = r[1]
	}
	return append(left, text[at:]...)
}

func withoutImports(file string, text []byte, names map[string]string) ([]byte, error) {
	fset := token.NewFileSet()
	parsed, err := parser.ParseFile(fset, file, text, 0)
	if err != nil {
		return nil, err
	}
	used := map[string]bool{}
	ast.Inspect(parsed, func(node ast.Node) bool {
		if call, ok := node.(*ast.SelectorExpr); ok {
			// Names of packages are the ones that the parser finds no declaration for.
			if id, ok := call.X.(*ast.Ident); ok && id.Obj == nil {
				used[id.Name] = true
			}
		}
		return true
	})
	var remove [][2]int
	for _, spec := range parsed.Imports {
		target, err := strconv.Unquote(spec.Path.Value)
		if err != nil {
			return nil, err
		}
		name := names[target]
		if spec.Name != nil {
			name = spec.Name.Name
		}
		if name == "_" && target == "embed" && bytes.Contains(text, []byte("//go:embed ")) {
			continue
		}
		if !used[name] {
			from, to := span(fset, spec, nil)
			remove = append(remove, [2]int{from, to})
		}
	}
	for _, node := range parsed.Decls {
		if group, ok := node.(*ast.GenDecl); ok && group.Tok == token.IMPORT && !group.Lparen.IsValid() {
			from, to := span(fset, group, nil)
			for i, r := range remove {
				if from <= r[0] && r[1] <= to {
					remove[i][0] = from
				}
			}
		}
	}
	return without(text, remove), nil
}

// writeDoors gives each private function of keep.txt a public one that only calls it, unless
// somebody wrote a door by hand. Methods always need one by hand.
func (g *graph) writeDoors(builds []*build, out string) (int, error) {
	byHand := map[string]bool{} // folder and name
	g.each(func(d *decl) {
		if d.origin == fromDoor {
			byHand[filepath.Join(filepath.Dir(d.file), d.name)] = true
		}
	})
	onLinux := map[string]bool{}
	g.each(func(d *decl) {
		if d.reached && d.fn && d.systems["linux"] {
			onLinux[filepath.Join(filepath.Dir(d.file), d.name)] = true
		}
	})

	type doorFile struct {
		pkg     string
		imports map[string]bool
		body    bytes.Buffer
	}
	files := map[string]*doorFile{}
	count := 0
	for _, b := range builds {
		if b.system.goos != "windows" {
			continue // keep.txt was made from the build for Windows
		}
		done := map[*decl]bool{}
		b.eachFile(func(file string, info *types.Info, syntax *ast.File) {
			for _, node := range syntax.Decls {
				fn, ok := node.(*ast.FuncDecl)
				if !ok || fn.Recv != nil || fn.Name.IsExported() || fn.Name.Name == "init" {
					continue
				}
				d := g.at(file, b.fset.Position(fn.Pos()).Offset)
				dir := filepath.Dir(file)
				door := doorName(fn.Name.Name)
				if d == nil || done[d] || !d.kept || d.test || d.origin != fromTcNo || byHand[filepath.Join(dir, door)] {
					continue
				}
				done[d] = true
				signature := info.Defs[fn.Name].Type().(*types.Signature)
				if signature.TypeParams().Len() > 0 {
					continue
				}
				name := "port_doors.go"
				if !onLinux[filepath.Join(dir, fn.Name.Name)] {
					name = "port_doors_windows.go"
				}
				place := filepath.Join(g.inside(dir), name)
				if files[place] == nil {
					files[place] = &doorFile{pkg: syntax.Name.Name, imports: map[string]bool{}}
				}
				f := files[place]
				here := info.Defs[fn.Name].Pkg()
				writeDoor(&f.body, door, fn.Name.Name, signature, func(p *types.Package) string {
					if p == here {
						return ""
					}
					f.imports[p.Path()] = true
					return p.Name()
				})
				count++
			}
		})
	}
	for place, f := range files {
		var text bytes.Buffer
		fmt.Fprintf(&text, "// Made by port/cut.\npackage %s\n\n", f.pkg)
		for target := range f.imports {
			fmt.Fprintf(&text, "import %q\n", target)
		}
		text.Write(f.body.Bytes())
		pretty, err := format.Source(text.Bytes())
		if err != nil {
			return 0, fmt.Errorf("%s: %w", place, err)
		}
		if err := writeFile(out, place, pretty); err != nil {
			return 0, err
		}
	}
	return count, nil
}

func doorName(private string) string {
	return "Port" + strings.ToUpper(private[:1]) + private[1:]
}

func writeDoor(out *bytes.Buffer, door, private string, signature *types.Signature, name types.Qualifier) {
	var params, args []string
	for i := range signature.Params().Len() {
		p := signature.Params().At(i)
		arg := p.Name()
		if arg == "" || arg == "_" || arg == private || arg == path.Base(p.Type().String()) {
			arg = fmt.Sprintf("arg%d", i)
		}
		kind := types.TypeString(p.Type(), name)
		if signature.Variadic() && i == signature.Params().Len()-1 {
			kind = "..." + types.TypeString(p.Type().(*types.Slice).Elem(), name)
			args = append(args, arg+"...")
		} else {
			args = append(args, arg)
		}
		params = append(params, arg+" "+kind)
	}
	var results []string
	for i := range signature.Results().Len() {
		results = append(results, types.TypeString(signature.Results().At(i).Type(), name))
	}
	back := ""
	if len(results) > 0 {
		back = "return "
	}
	fmt.Fprintf(out, "\nfunc %s(%s) (%s) { %s%s(%s) }\n", door, strings.Join(params, ", "),
		strings.Join(results, ", "), back, private, strings.Join(args, ", "))
}
