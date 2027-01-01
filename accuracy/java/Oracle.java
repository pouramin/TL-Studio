// Every call javac's own parser finds: [file, line of the name, name, enclosing
// declaration, what kind that is]. Files are given on standard input.
import com.sun.source.tree.*;
import com.sun.source.util.*;
import java.io.*;
import java.nio.file.*;
import java.util.*;
import javax.tools.*;

public class Oracle {
    public static void main(String[] args) throws IOException {
        var root = Path.of(args[0]);
        var files = new BufferedReader(new InputStreamReader(System.in)).lines()
            .filter(f -> f.endsWith(".java")).toList();
        var compiler = ToolProvider.getSystemJavaCompiler();
        var out = new ArrayList<String>();
        try (var manager = compiler.getStandardFileManager(null, null, null)) {
            for (var file : files) {
                var units = manager.getJavaFileObjects(root.resolve(file).toFile());
                var task = (JavacTask) compiler.getTask(null, manager, d -> {}, null, null, units);
                var positions = Trees.instance(task).getSourcePositions();
                for (var unit : task.parse()) {
                    var lines = unit.getLineMap();
                    new TreeScanner<Void, String[]>() {
                        void add(Tree end, String name, String[] in) {
                            long at = positions.getEndPosition(unit, end);
                            // Made up by the compiler, e.g. for `A, B` in an enum.
                            if (at <= 0) return;
                            out.add("[\"" + file + "\"," + lines.getLineNumber(at - 1) + ",\"" + name + "\","
                                + (in[0] == null ? "null" : "\"" + in[0] + "\"") + ",\"" + in[1] + "\"]");
                        }
                        @Override public Void visitClass(ClassTree c, String[] in) {
                            var name = c.getSimpleName().toString();
                            return super.visitClass(c, name.isEmpty() ? in : new String[] {name, "class"});
                        }
                        String owner;
                        @Override public Void visitMethod(MethodTree m, String[] in) {
                            var name = m.getName().contentEquals("<init>") ? in[0] : m.getName().toString();
                            return super.visitMethod(m, new String[] {name, "method"});
                        }
                        @Override public Void visitMethodInvocation(MethodInvocationTree call, String[] in) {
                            var target = call.getMethodSelect();
                            String name = target instanceof MemberSelectTree s ? s.getIdentifier().toString()
                                : target instanceof IdentifierTree i ? i.getName().toString() : null;
                            if (name != null && !name.equals("this") && !name.equals("super")) add(target, name, in);
                            return super.visitMethodInvocation(call, in);
                        }
                        @Override public Void visitNewClass(NewClassTree n, String[] in) {
                            Tree type = n.getIdentifier();
                            if (type instanceof ParameterizedTypeTree p) type = p.getType();
                            if (type instanceof AnnotatedTypeTree a) type = a.getUnderlyingType();
                            String name = type instanceof MemberSelectTree s ? s.getIdentifier().toString()
                                : type.toString();
                            // An enum constant is written without `new`.
                            if (positions.getStartPosition(unit, n) >= 0 && !in[1].equals("constant")) add(type, name, in);
                            return super.visitNewClass(n, in);
                        }
                        @Override public Void visitVariable(VariableTree v, String[] in) {
                            var init = v.getInitializer();
                            if (init instanceof NewClassTree n
                                    && positions.getStartPosition(unit, n.getIdentifier()) == positions.getStartPosition(unit, v)) {
                                // `A, B(1)` in an enum: only what is inside counts.
                                scan(n.getArguments(), in);
                                scan(n.getClassBody(), in);
                                return null;
                            }
                            return super.visitVariable(v, in);
                        }
                    }.scan(unit, new String[] {null, "top"});
                }
            }
        }
        System.out.println("[" + String.join(",", out) + "]");
    }
}
