# Every call Ruby's own parser (Ripper) finds: [file, line of the name, name,
# enclosing declaration, what kind that is]. Files are given on standard input.
require "ripper"
require "json"

$out = []

def token(node)
  node.is_a?(Array) && node[0].is_a?(Symbol) && node[0].start_with?("@") ? node : nil
end

def declared(node)
  case node[0]
  when :def then [token(node[1])&.[](1), "def"]
  when :defs then [token(node[3])&.[](1), "def"]
  when :class, :module
    path = node[1]
    path = path[1..].reverse.find { |p| p.is_a?(Array) } while path && !token(path)
    [path&.[](1), "class"]
  end
end

def walk(node, file, inside, target = false)
  return unless node.is_a?(Array)
  return node.each { |child| walk(child, file, inside) } unless node[0].is_a?(Symbol)

  name = case node[0]
         when :call, :field then node[3]
         when :command_call then node[3]
         when :command, :fcall then node[1]
         end
  name = token(name)
  # `a.b = 1` calls `b=`, which the index records as a call of `b`.
  if name && %w[@ident @const].include?(name[0].to_s)
    $out << [file, name[2][0], name[1], inside[0], inside[1]]
  end
  if (found = declared(node)) && found[0]
    inside = found
  end
  node[1..].each { |child| walk(child, file, inside) }
end

STDIN.read.split("\n").each do |file|
  next unless file.end_with?(".rb")

  tree = Ripper.sexp(File.read(File.join(ARGV[0], file)))
  walk(tree, file, [nil, "top"]) if tree
end
puts JSON.generate($out)
