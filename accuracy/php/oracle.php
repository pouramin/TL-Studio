<?php
// Every call PHP-Parser finds: [file, line of the name, name, enclosing
// declaration, what kind that is]. Files are given on standard input.
require __DIR__ . '/vendor/autoload.php';

use PhpParser\Node;
use PhpParser\NodeTraverser;
use PhpParser\NodeVisitorAbstract;
use PhpParser\ParserFactory;

$parser = (new ParserFactory())->createForNewestSupportedVersion();
$out = [];
foreach (explode("\n", stream_get_contents(STDIN)) as $file) {
    if (!str_ends_with($file, '.php')) {
        continue;
    }
    $visitor = new class($file) extends NodeVisitorAbstract {
        public array $found = [];
        private array $inside = [[null, 'top']];
        public function __construct(private string $file) {}
        private function declares(Node $node): ?array
        {
            if ($node instanceof Node\Stmt\Function_ || $node instanceof Node\Stmt\ClassMethod) {
                return [$node->name->toString(), 'function'];
            }
            if ($node instanceof Node\Stmt\ClassLike && $node->name) {
                return [$node->name->toString(), 'class'];
            }
            return null;
        }
        public function enterNode(Node $node)
        {
            if ($declared = $this->declares($node)) {
                $this->inside[] = $declared;
            }
            $name = null;
            if ($node instanceof Node\Expr\FuncCall && $node->name instanceof Node\Name) {
                $name = $node->name;
            } elseif (
                ($node instanceof Node\Expr\MethodCall || $node instanceof Node\Expr\NullsafeMethodCall
                    || $node instanceof Node\Expr\StaticCall) && $node->name instanceof Node\Identifier
            ) {
                $name = $node->name;
            } elseif ($node instanceof Node\Expr\New_ && $node->class instanceof Node\Name) {
                $name = $node->class;
            }
            if ($name) {
                $text = $name instanceof Node\Name ? $name->getLast() : $name->toString();
                [$in, $kind] = end($this->inside);
                $this->found[] = [$this->file, $name->getStartLine(), $text, $in, $kind];
            }
        }
        public function leaveNode(Node $node)
        {
            if ($this->declares($node)) {
                array_pop($this->inside);
            }
        }
    };
    $traverser = new NodeTraverser();
    $traverser->addVisitor($visitor);
    $traverser->traverse($parser->parse(file_get_contents($argv[1] . '/' . $file)) ?? []);
    array_push($out, ...$visitor->found);
}
echo json_encode($out);
