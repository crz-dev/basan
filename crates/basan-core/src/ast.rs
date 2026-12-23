use crate::diag::Span;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Bool,
    Str,
    Float,
    List(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Result(Box<Type>),
    /// A parsed JSON value. Kept opaque so the runtime can stay dependency-free.
    Json,
    Fn(Vec<Type>, Box<Type>),
    /// A generic type parameter such as `T` inside a generic function.
    Param(String),
    /// `Pair<int, string>`: a generic struct or enum with type arguments.
    Generic(String, Vec<Type>),
    Named(String),
    Unit,
}

impl Type {
    pub fn is_unit(&self) -> bool {
        matches!(self, Type::Unit)
    }

    /// Types that support comparison and can be printed with Display.
    pub fn is_scalar(&self) -> bool {
        matches!(self, Type::Int | Type::Bool | Type::Str | Type::Float)
    }

    /// Types that own heap data and need cloning when moved out of a variable
    /// or field in generated Rust.
    pub fn is_owned(&self) -> bool {
        matches!(
            self,
            Type::Str
                | Type::List(_)
                | Type::Map(_, _)
                | Type::Result(_)
                | Type::Json
                | Type::Param(_)
                | Type::Generic(_, _)
                | Type::Named(_)
        )
    }

    /// True when a function type appears anywhere inside this type.
    pub fn contains_fn(&self) -> bool {
        match self {
            Type::Fn(_, _) => true,
            Type::List(inner) | Type::Result(inner) => inner.contains_fn(),
            Type::Map(key, value) => key.contains_fn() || value.contains_fn(),
            Type::Generic(_, args) => args.iter().any(Type::contains_fn),
            _ => false,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Int => f.write_str("int"),
            Type::Bool => f.write_str("bool"),
            Type::Str => f.write_str("string"),
            Type::Float => f.write_str("float"),
            Type::List(inner) => write!(f, "[{inner}]"),
            Type::Map(key, value) => write!(f, "{{{key}: {value}}}"),
            Type::Result(inner) => write!(f, "Result[{inner}]"),
            Type::Json => f.write_str("Json"),
            Type::Fn(params, ret) => {
                write!(f, "fn(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{p}")?;
                }
                write!(f, ") -> {ret}")
            }
            Type::Param(name) => f.write_str(name),
            Type::Generic(name, args) => {
                write!(f, "{name}<")?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                f.write_str(">")
            }
            Type::Named(name) => f.write_str(name),
            Type::Unit => f.write_str("unit"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Module {
    /// Import paths as written, retained so the formatter can round-trip them.
    pub imports: Vec<ImportDecl>,
    /// Functions implemented in the project's `rust/shim.rs`.
    pub externs: Vec<ExternDecl>,
    pub structs: Vec<StructDecl>,
    pub enums: Vec<EnumDecl>,
    pub traits: Vec<TraitDecl>,
    pub impls: Vec<ImplDecl>,
    pub fns: Vec<FnDecl>,
}

#[derive(Clone, Debug)]
pub struct TypeParam {
    pub name: String,
    pub bounds: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TraitDecl {
    pub name: String,
    /// Signatures only; `body` is empty.
    pub methods: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ImplDecl {
    pub trait_name: String,
    pub type_name: String,
    pub methods: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub variants: Vec<EnumVariant>,
    pub methods: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EnumVariant {
    pub name: String,
    pub payload: Vec<Type>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ExternDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub ret: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ImportDecl {
    pub path: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<Field>,
    pub methods: Vec<FnDecl>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub ret: Type,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let {
        name: String,
        mutable: bool,
        ty: Option<Type>,
        init: Expr,
    },
    /// Assignment to a variable, a struct field (`p.x`), or a list element
    /// (`xs[i]`). The parser guarantees the target is one of those forms.
    Set {
        target: Expr,
        value: Expr,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<ElseBranch>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
    },
    ForEach {
        var: String,
        /// Second binding for `for k, v in map { }`; `None` iterates list or
        /// string values (and map keys).
        var2: Option<String>,
        iterable: Expr,
        body: Vec<Stmt>,
    },
    Match {
        scrutinee: Expr,
        arms: Vec<MatchArm>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    Print(Expr),
    ExprStmt(Expr),
}

#[derive(Clone, Debug)]
pub enum ElseBranch {
    Else(Vec<Stmt>),
    ElseIf(Box<Stmt>),
}

#[derive(Clone, Debug)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Pattern {
    Variant {
        /// Optional `Enum::` qualifier; `None` means the scrutinee's enum.
        enum_name: Option<String>,
        variant: String,
        binds: Vec<String>,
    },
    Wildcard,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// Compact expression id; the checker stores resolved types by id.
    pub id: u32,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(String),
    List(Vec<Expr>),
    MapLit(Vec<(Expr, Expr)>),
    Index(Box<Expr>, Box<Expr>),
    Slice {
        object: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    Field(Box<Expr>, String),
    StructLit {
        name: String,
        type_args: Vec<Type>,
        fields: Vec<(String, Expr)>,
    },
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// `Color::Red` or `Shape::Circle(1.0)`.
    EnumLit {
        enum_name: String,
        type_args: Vec<Type>,
        variant: String,
        args: Vec<Expr>,
    },
    /// Anonymous function, currently allowed only as a `map`/`filter`/`reduce`
    /// argument.
    Closure {
        params: Vec<(String, Option<Type>)>,
        ret: Option<Type>,
        body: Vec<Stmt>,
    },
    /// Postfix `?`: unwrap an `Ok` value or propagate an `Err`.
    Propagate(Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span, id: u32) -> Self {
        Expr { kind, span, id }
    }
}
