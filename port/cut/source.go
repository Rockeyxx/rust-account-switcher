package main

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"golang.org/x/tools/go/packages"
)

type system struct{ goos string }

var systems = []system{{"windows"}, {"linux"}}

type origin int

const (
	fromTcNo origin = iota
	fromStandIn
	fromDoor
)

// source is TcNo's code with the stand-ins and doors laid over it in memory. Replaced functions are
// blanked out, so that the line numbers stay the ones of keep.txt.
type source struct {
	root     string
	overlay  map[string][]byte
	origins  map[string]origin
	standIns int
}

func newSource(root string) *source {
	return &source{root: root, overlay: map[string][]byte{}, origins: map[string]origin{}}
}

func (s *source) read(file string) ([]byte, error) {
	if text, ok := s.overlay[file]; ok {
		return text, nil
	}
	return os.ReadFile(file)
}

// addFolder lays all Go files below a folder over the same place in TcNo.
func (s *source) addFolder(folder string, from origin) error {
	return filepath.WalkDir(folder, func(path string, entry fs.DirEntry, err error) error {
		if err != nil || entry.IsDir() || filepath.Ext(path) != ".go" {
			return err
		}
		inside, err := filepath.Rel(folder, path)
		if err != nil {
			return err
		}
		target := filepath.Join(s.root, inside)
		if _, err := os.Stat(target); err == nil {
			return fmt.Errorf("%s has the name of a file of TcNo", path)
		}
		text, err := os.ReadFile(path)
		s.overlay[target], s.origins[target] = text, from
		return err
	})
}

// addStandIns replaces the functions of stubs.txt. The list and the Go files must name the same.
func (s *source) addStandIns(folder, list string) error {
	if err := s.addFolder(folder, fromStandIn); err != nil {
		return err
	}
	listed, err := readNames(list)
	if err != nil {
		return err
	}

	replaced := map[string]map[string]bool{} // folder of the package, then receiver and name
	for file := range s.origins {
		parsed, err := parser.ParseFile(token.NewFileSet(), file, s.overlay[file], 0)
		if err != nil {
			return err
		}
		dir := filepath.Dir(file)
		pkg, err := filepath.Rel(filepath.Join(s.root, "internal"), dir)
		if err != nil {
			return err
		}
		if replaced[dir] == nil {
			replaced[dir] = map[string]bool{}
		}
		for _, d := range parsed.Decls {
			fn, ok := d.(*ast.FuncDecl)
			if !ok {
				continue
			}
			name := filepath.ToSlash(pkg) + "." + fn.Name.Name
			if listed[name] {
				replaced[dir][funcKey(fn)] = true
				delete(listed, name)
				s.standIns++
			} else if !strings.HasPrefix(fn.Name.Name, "port") {
				return fmt.Errorf("the stand-in %s is not in stubs.txt", name)
			}
		}
	}
	if len(listed) > 0 {
		return fmt.Errorf("stubs.txt names functions without a stand-in: %v", listed)
	}
	for dir, names := range replaced {
		if err := s.blank(dir, names); err != nil {
			return err
		}
	}
	return nil
}

// blank takes the original functions away from all files of a package.
func (s *source) blank(dir string, names map[string]bool) error {
	files, err := filepath.Glob(filepath.Join(dir, "*.go"))
	if err != nil {
		return err
	}
	for _, file := range files {
		text, err := s.read(file)
		if err != nil {
			return err
		}
		fset := token.NewFileSet()
		parsed, err := parser.ParseFile(fset, file, text, parser.ParseComments)
		if err != nil {
			return err
		}
		changed := slices.Clone(text)
		for _, d := range parsed.Decls {
			if fn, ok := d.(*ast.FuncDecl); ok && names[funcKey(fn)] {
				from, to := span(fset, fn, fn.Doc)
				for i := from; i < to; i++ {
					if changed[i] != '\n' {
						changed[i] = ' '
					}
				}
			}
		}
		if string(changed) != string(text) {
			s.overlay[file] = changed
		}
	}
	return nil
}

// funcKey is the name of a function, with the type it belongs to.
func funcKey(fn *ast.FuncDecl) string {
	if fn.Recv == nil {
		return fn.Name.Name
	}
	t := fn.Recv.List[0].Type
	if star, ok := t.(*ast.StarExpr); ok {
		t = star.X
	}
	if generic, ok := t.(*ast.IndexExpr); ok {
		t = generic.X
	}
	return t.(*ast.Ident).Name + "." + fn.Name.Name
}

// span is the part of the file that a declaration takes, with its comment.
func span(fset *token.FileSet, node ast.Node, doc *ast.CommentGroup) (from, to int) {
	from = fset.Position(node.Pos()).Offset
	if doc != nil {
		from = fset.Position(doc.Pos()).Offset
	}
	return from, fset.Position(node.End()).Offset
}

// build is the code as one system sees it.
type build struct {
	system   system
	fset     *token.FileSet
	packages []*packages.Package
}

func (s *source) load(system system, patterns []string) (*build, error) {
	fset := token.NewFileSet()
	loaded, err := packages.Load(&packages.Config{
		Mode: packages.NeedName | packages.NeedFiles | packages.NeedCompiledGoFiles | packages.NeedImports |
			packages.NeedDeps | packages.NeedTypes | packages.NeedSyntax | packages.NeedTypesInfo | packages.NeedModule,
		Dir:     s.root,
		Fset:    fset,
		Overlay: s.overlay,
		Tests:   true,
		Env: append(os.Environ(), "GOOS="+system.goos, "GOARCH=amd64", "CGO_ENABLED=0",
			"GOPROXY=off", "GOFLAGS=-mod=readonly", "GOWORK=off"),
	}, patterns...)
	if err != nil {
		return nil, fmt.Errorf("loading for %s: %w", system.goos, err)
	}
	b := &build{system: system, fset: fset}
	packages.Visit(loaded, nil, func(p *packages.Package) {
		if p.PkgPath == module || strings.HasPrefix(p.PkgPath, module+"/") {
			b.packages = append(b.packages, p)
		}
	})
	return b, nil
}
