package main

import (
	"bufio"
	"encoding/json"
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"strings"
)

func main() {
	out := [][]any{}
	lines := bufio.NewScanner(os.Stdin)
	for lines.Scan() {
		file := lines.Text()
		if !strings.HasSuffix(file, ".go") {
			continue
		}
		set := token.NewFileSet()
		tree, err := parser.ParseFile(set, filepath.Join(os.Args[1], file), nil, 0)
		if err != nil {
			panic(err)
		}
		var walk func(n ast.Node, caller any, kind string)
		walk = func(n ast.Node, caller any, kind string) {
			ast.Inspect(n, func(c ast.Node) bool {
				switch c := c.(type) {
				case *ast.FuncDecl:
					if c != n {
						walk(c, c.Name.Name, "func")
						return false
					}
				case *ast.TypeSpec:
					if c != n {
						walk(c, c.Name.Name, "type")
						return false
					}
				case *ast.CallExpr:
					f := ast.Unparen(c.Fun)
					switch x := f.(type) {
					case *ast.IndexExpr:
						f = x.X
					case *ast.IndexListExpr:
						f = x.X
					}
					var id *ast.Ident
					switch x := f.(type) {
					case *ast.Ident:
						id = x
					case *ast.SelectorExpr:
						id = x.Sel
					}
					if id != nil {
						out = append(out, []any{file, set.Position(id.Pos()).Line, id.Name, caller, kind})
					}
				}
				return true
			})
		}
		walk(tree, nil, "top")
	}
	json.NewEncoder(os.Stdout).Encode(out)
}
