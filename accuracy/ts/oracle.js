const ts = require('typescript'), fs = require('fs'), path = require('path');
const root = process.argv[2], out = [];
const isFn = n => n && (ts.isArrowFunction(n) || ts.isFunctionExpression(n));
function declared(n) {
  const name = x => x && (x.text ?? x.getText());
  if ((ts.isFunctionDeclaration(n) || ts.isFunctionExpression(n)) && n.name) return [name(n.name), 'function'];
  if (ts.isConstructorDeclaration(n)) return ['constructor', 'constructor'];
  if ((ts.isMethodDeclaration(n) || ts.isGetAccessor(n) || ts.isSetAccessor(n)) && n.body) return [name(n.name), 'method'];
  if (ts.isVariableDeclaration(n) && isFn(n.initializer)) return [name(n.name), 'const = fn'];
  if (ts.isPropertyDeclaration(n) && isFn(n.initializer)) return [name(n.name), 'class field = fn'];
  if (ts.isPropertyAssignment(n) && isFn(n.initializer)) return [name(n.name), 'object {key: fn}'];
  if (ts.isBinaryExpression(n) && n.operatorToken.kind === ts.SyntaxKind.EqualsToken && isFn(n.right))
    return [name(ts.isPropertyAccessExpression(n.left) ? n.left.name : n.left), 'x.y = fn'];
  if (ts.isClassDeclaration(n) && n.name) return [name(n.name), 'class'];
  if (ts.isInterfaceDeclaration(n) || ts.isTypeAliasDeclaration(n) || ts.isEnumDeclaration(n)) return [name(n.name), 'type'];
}
for (const file of fs.readFileSync(0, 'utf8').split('\n')) {
  if (!/\.(ts|tsx|js|jsx|mjs|cjs|mts|cts)$/.test(file)) continue;
  const sf = ts.createSourceFile(file, fs.readFileSync(path.join(root, file), 'utf8'), ts.ScriptTarget.Latest, true);
  (function walk(n, caller, kind) {
    const d = declared(n); if (d) [caller, kind] = d;
    let t = ts.isCallExpression(n) || ts.isNewExpression(n) ? n.expression : ts.isTaggedTemplateExpression(n) ? n.tag : null;
    if (t) {
      while (ts.isNonNullExpression(t) || ts.isParenthesizedExpression(t)) t = t.expression;
      const id = ts.isPropertyAccessExpression(t) ? t.name : ts.isIdentifier(t) ? t : null;
      if (id) out.push([file, sf.getLineAndCharacterOfPosition(id.getStart()).line + 1, id.text, caller, kind]);
    }
    ts.forEachChild(n, c => walk(c, caller, kind));
  })(sf, null, 'top');
}
console.log(JSON.stringify(out));
