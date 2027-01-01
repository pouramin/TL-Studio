//! Per-language knowledge. Adding a language means adding one entry here.

use tree_sitter::Language;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Rust,
    Python,
    TypeScript,
    Tsx,
    JavaScript,
    Go,
    Java,
    CSharp,
    Php,
    Ruby,
    C,
}

impl Lang {
    pub fn from_extension(ext: &str) -> Option<Self> {
        Some(match ext {
            "rs" => Self::Rust,
            "py" => Self::Python,
            "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "go" => Self::Go,
            "java" => Self::Java,
            "cs" if cfg!(feature = "csharp") => Self::CSharp,
            "php" => Self::Php,
            "rb" if cfg!(feature = "ruby") => Self::Ruby,
            "c" | "h" => Self::C,
            _ => return None,
        })
    }

    pub fn grammar(self) -> Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Java => tree_sitter_java::LANGUAGE.into(),
            #[cfg(feature = "csharp")]
            Self::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            #[cfg(not(feature = "csharp"))]
            Self::CSharp => unreachable!("no file is taken for C#"),
            Self::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            #[cfg(feature = "ruby")]
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            #[cfg(not(feature = "ruby"))]
            Self::Ruby => unreachable!("no file is taken for Ruby"),
            Self::C => tree_sitter_c::LANGUAGE.into(),
        }
    }

    /// Symbol kind declared by a syntax node of this type.
    pub fn symbol_kind(self, node: &str) -> Option<&'static str> {
        Some(match (self, node) {
            (Self::Rust, "function_item" | "function_signature_item") => "function",
            (Self::Rust, "struct_item") => "struct",
            (Self::Rust, "enum_item") => "enum",
            (Self::Rust, "trait_item") => "trait",
            (Self::Rust, "mod_item") => "module",
            (Self::Python, "function_definition") => "function",
            (Self::Python, "class_definition") => "class",
            (Self::Go, "function_declaration") => "function",
            (Self::Go, "method_declaration") => "method",
            (Self::Go, "type_spec") => "type",
            (Self::Java | Self::CSharp, "method_declaration") => "method",
            (Self::Java | Self::CSharp, "constructor_declaration") => "constructor",
            (Self::Java | Self::CSharp, "class_declaration") => "class",
            (Self::Java | Self::CSharp, "interface_declaration") => "interface",
            (Self::Java | Self::CSharp, "enum_declaration") => "enum",
            (Self::Java | Self::CSharp, "record_declaration") => "record",
            (Self::CSharp, "struct_declaration") => "struct",
            (Self::CSharp, "local_function_statement") => "function",
            (Self::Php, "function_definition") => "function",
            (Self::Php, "method_declaration") => "method",
            (Self::Php, "class_declaration") => "class",
            (Self::Php, "interface_declaration") => "interface",
            (Self::Php, "trait_declaration") => "trait",
            (Self::Php, "enum_declaration") => "enum",
            (Self::Ruby, "method" | "singleton_method") => "method",
            (Self::Ruby, "class") => "class",
            (Self::Ruby, "module") => "module",
            // Only where the function or type is defined, not declared.
            (Self::C, "function_definition") => "function",
            (Self::C, "struct_specifier") => "struct",
            (Self::C, "enum_specifier") => "enum",
            (Self::C, "type_definition") => "type",
            (
                Self::TypeScript | Self::Tsx | Self::JavaScript,
                // The last two only when named: `run(function retry() {})`.
                "function_declaration"
                | "generator_function_declaration"
                | "function_expression"
                | "generator_function",
            ) => "function",
            (Self::TypeScript | Self::Tsx | Self::JavaScript, "class_declaration") => "class",
            (Self::TypeScript | Self::Tsx | Self::JavaScript, "method_definition") => "method",
            (Self::TypeScript | Self::Tsx, "interface_declaration") => "interface",
            (Self::TypeScript | Self::Tsx, "type_alias_declaration") => "type",
            (Self::TypeScript | Self::Tsx, "enum_declaration") => "enum",
            _ => return None,
        })
    }

    pub fn is_call(self, node: &str) -> bool {
        match self {
            Self::Python => node == "call",
            // The grammar reads `F[T](x)` as a conversion to a generic type.
            Self::Go => matches!(node, "call_expression" | "type_conversion_expression"),
            Self::Java => matches!(node, "method_invocation" | "object_creation_expression"),
            Self::CSharp => matches!(node, "invocation_expression" | "object_creation_expression"),
            Self::Php => matches!(
                node,
                "function_call_expression"
                    | "member_call_expression"
                    | "nullsafe_member_call_expression"
                    | "scoped_call_expression"
                    | "object_creation_expression"
            ),
            Self::Ruby => node == "call",
            _ => matches!(node, "call_expression" | "new_expression"),
        }
    }
}
