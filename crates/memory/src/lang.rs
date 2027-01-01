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
            _ => matches!(node, "call_expression" | "new_expression"),
        }
    }
}
