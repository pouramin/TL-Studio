import ast, json, sys, pathlib, warnings
warnings.filterwarnings("ignore")
root = pathlib.Path(sys.argv[1]); out = []
def walk(n, caller, kind, file):
    if isinstance(n, ast.Call):
        f = n.func
        name = f.id if isinstance(f, ast.Name) else f.attr if isinstance(f, ast.Attribute) else None
        if name: out.append([file, f.end_lineno, name, caller, kind])
    if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
        for d in n.decorator_list: walk(d, caller, kind, file)
        k = "class" if isinstance(n, ast.ClassDef) else "def"
        for c in ast.iter_child_nodes(n):
            if c not in n.decorator_list: walk(c, n.name, k, file)
        return
    for c in ast.iter_child_nodes(n): walk(c, caller, kind, file)
for file in sys.stdin.read().split("\n"):
    if file.endswith(".py"):
        walk(ast.parse((root / file).read_bytes()), None, "top", file)
print(json.dumps(out))
