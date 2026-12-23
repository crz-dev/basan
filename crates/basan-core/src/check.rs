use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::{HashMap, HashSet};

/// A successfully checked module plus the resolved type of every expression.
#[derive(Clone, Debug)]
pub enum CallKind {
    Builtin(String),
    Function(String),
    Extern(String),
    Method(String),
    /// An unqualified enum constructor: `Paid(2)` for `Order::Paid(2)`.
    EnumVariant(String, String),
    /// A call through a local value of function type.
    Value,
}

impl CallKind {
    pub fn name(&self) -> &str {
        match self {
            CallKind::Builtin(name)
            | CallKind::Function(name)
            | CallKind::Extern(name)
            | CallKind::Method(name)
            | CallKind::EnumVariant(_, name) => name,
            CallKind::Value => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Checked {
    pub module: Module,
    pub expr_types: Vec<Type>,
    /// Inferred parameter and return types for closure expressions, keyed by
    /// expression id (closures do not have a first-class function type yet).
    pub closure_types: std::collections::HashMap<u32, (Vec<Type>, Type)>,
    /// How each call expression resolved: builtin, function, extern, method or
    /// a local function value.
    pub calls: std::collections::HashMap<u32, CallKind>,
}

impl Checked {
    pub fn expr_type(&self, expr: &Expr) -> Type {
        self.expr_types
            .get(expr.id as usize)
            .cloned()
            .unwrap_or(Type::Unit)
    }

    pub fn closure_signature(&self, id: u32) -> Option<&(Vec<Type>, Type)> {
        self.closure_types.get(&id)
    }

    pub fn call_kind(&self, id: u32) -> Option<&CallKind> {
        self.calls.get(&id)
    }
}

#[derive(Clone, Debug)]
struct FnSig {
    params: Vec<Type>,
    ret: Type,
    type_params: Vec<TypeParam>,
}

#[derive(Clone, Debug)]
struct StructInfo {
    fields: Vec<(String, Type)>,
    methods: HashMap<String, FnSig>,
    type_params: Vec<String>,
}

#[derive(Clone, Debug)]
struct EnumInfo {
    variants: Vec<(String, Vec<Type>)>,
    methods: HashMap<String, FnSig>,
    type_params: Vec<String>,
}

/// Names that would collide with Rust types emitted by codegen.
const RESERVED_TYPE_NAMES: &[&str] = &[
    "String", "Vec", "Box", "Result", "Json", "Clone", "Debug", "i32", "i64", "u32", "u64",
    "usize", "f64", "str", "char",
];

impl StructInfo {
    fn field(&self, name: &str) -> Option<&Type> {
        self.fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, ty)| ty)
    }
}

#[derive(Clone, Debug)]
struct Var {
    ty: Type,
}

fn is_empty_list(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::List(items) if items.is_empty())
}

fn is_empty_map(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::MapLit(pairs) if pairs.is_empty())
}

/// Map keys must have a total order in the BTreeMap backend.
fn map_key_ok(t: &Type) -> bool {
    matches!(t, Type::Int | Type::Bool | Type::Str)
}

/// `err(...)` produces `Result[unit]` until context supplies the payload type;
/// that bottom value fits any `Result[T]`.
fn fits(expected: &Type, actual: &Type) -> bool {
    if expected == actual {
        return true;
    }
    match (expected, actual) {
        // `err(...)` produces `Result[unit]` until context supplies the
        // payload type.
        (Type::Result(e), Type::Result(a)) => {
            (**e != Type::Unit && **a == Type::Unit) || fits(e, a)
        }
        (Type::List(e), Type::List(a)) => fits(e, a),
        (Type::Map(ek, ev), Type::Map(ak, av)) => fits(ek, ak) && fits(ev, av),
        _ => false,
    }
}

/// The variable at the root of an assignment target (`p.x.y[i]` -> `p`).
fn root_var(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Var(name) => Some(name),
        ExprKind::Field(object, _) => root_var(object),
        ExprKind::Index(list, _) => root_var(list),
        _ => None,
    }
}

pub fn check(module: Module) -> Result<Checked, Vec<Diag>> {
    check_with_entry(module, true)
}

/// `require_main` is false for `xuan test`, where tests live in a file that may
/// not have an entry point.
pub fn check_with_entry(module: Module, require_main: bool) -> Result<Checked, Vec<Diag>> {
    let mut module = module;
    let mut checker = Checker {
        fns: HashMap::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
        traits: HashMap::new(),
        impls: Vec::new(),
        type_params: HashSet::new(),
        type_bounds: HashMap::new(),
        scopes: Vec::new(),
        types: Vec::new(),
        closure_types: HashMap::new(),
        calls: HashMap::new(),
        externs: HashSet::new(),
        errors: Vec::new(),
        ret: Type::Unit,
        loop_depth: 0,
        main_fn: false,
        in_closure: false,
        closure_ret: None,
        in_method: false,
    };

    // First reserve every struct and function name, so field and parameter
    // types can refer forward without ordering rules.
    for s in &module.structs {
        let mut seen_params = HashSet::new();
        for tp in &s.type_params {
            if !seen_params.insert(tp.clone()) {
                checker.error(
                    s.span,
                    format!("type parameter `{tp}` appears more than once"),
                );
            }
        }
        if RESERVED_TYPE_NAMES.contains(&s.name.as_str()) {
            checker.error(
                s.span,
                format!(
                    "struct name `{}` conflicts with a Rust type used by codegen",
                    s.name
                ),
            );
        }
        if checker.structs.contains_key(&s.name) {
            checker.error(s.span, format!("struct `{}` is defined twice", s.name));
        } else {
            checker
                .structs
                .insert(s.name.clone(), StructInfo { fields: Vec::new(), methods: HashMap::new(), type_params: s.type_params.clone() });
        }
    }
    for e in &module.enums {
        let mut seen_params = HashSet::new();
        for tp in &e.type_params {
            if !seen_params.insert(tp.clone()) {
                checker.error(
                    e.span,
                    format!("type parameter `{tp}` appears more than once"),
                );
            }
        }
        if e.variants.is_empty() {
            checker.error(e.span, format!("enum `{}` needs at least one variant", e.name));
        }
        if RESERVED_TYPE_NAMES.contains(&e.name.as_str()) {
            checker.error(
                e.span,
                format!(
                    "enum name `{}` conflicts with a Rust type used by codegen",
                    e.name
                ),
            );
        }
        if checker.structs.contains_key(&e.name) {
            checker.error(
                e.span,
                format!("`{}` is already used as a struct name", e.name),
            );
        }
        if checker.enums.contains_key(&e.name) {
            checker.error(e.span, format!("enum `{}` is defined twice", e.name));
        } else {
            checker
                .enums
                .insert(e.name.clone(), EnumInfo { variants: Vec::new(), methods: HashMap::new(), type_params: e.type_params.clone() });
        }
    }
    // Reserve trait names before function signatures so bounds can refer to
    // them regardless of declaration order.
    for t in &module.traits {
        if checker.structs.contains_key(&t.name) || checker.enums.contains_key(&t.name) {
            checker.error(
                t.span,
                format!("`{}` is already used as a type name", t.name),
            );
        }
        if checker.traits.contains_key(&t.name) {
            checker.error(t.span, format!("trait `{}` is defined twice", t.name));
        } else {
            checker.traits.insert(t.name.clone(), HashMap::new());
        }
    }
    for f in &module.fns {
        if checker.structs.contains_key(&f.name) {
            checker.error(
                f.span,
                format!("`{}` is already used as a struct name", f.name),
            );
        }
        checker.type_params = f.type_params.iter().map(|tp| tp.name.clone()).collect();
        let mut seen_params = HashSet::new();
        for tp in &f.type_params {
            if !seen_params.insert(tp.name.clone()) {
                checker.error(
                    f.span,
                    format!("type parameter `{}` appears more than once", tp.name),
                );
            }
            for bound in &tp.bounds {
                if !checker.traits.contains_key(bound) {
                    checker.error(
                        f.span,
                        format!("unknown trait `{bound}` in the bounds of `{}`", tp.name),
                    );
                }
            }
        }
        let params = f
            .params
            .iter()
            .map(|p| checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int))
            .collect();
        let ret = checker.resolve_type(&f.ret, f.span).unwrap_or(Type::Unit);
        let sig = FnSig {
            params,
            ret,
            type_params: f.type_params.clone(),
        };
        if checker.fns.insert(f.name.clone(), sig).is_some() {
            checker.error(f.span, format!("function `{}` is defined twice", f.name));
        }
    }
    checker.type_params.clear();

    // Extern functions are callable like project functions but implemented in
    // `rust/shim.rs`. Register their signatures so calls type-check.
    for e in &module.externs {
        if e.name == "main" {
            checker.error(e.span, "`main` cannot be extern");
        }
        if checker.structs.contains_key(&e.name) {
            checker.error(
                e.span,
                format!("`{}` is already used as a struct name", e.name),
            );
        }
        let params = e
            .params
            .iter()
            .map(|p| checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int))
            .collect();
        let ret = checker.resolve_type(&e.ret, e.span).unwrap_or(Type::Unit);
        let sig = FnSig {
            params,
            ret,
            type_params: Vec::new(),
        };
        if checker.fns.insert(e.name.clone(), sig).is_some() {
            checker.error(e.span, format!("function `{}` is defined twice", e.name));
        }
        checker.externs.insert(e.name.clone());
    }

    // Resolve struct fields now that all names exist.
    for s in &module.structs {
        checker.type_params = s.type_params.iter().cloned().collect();
        let mut fields = Vec::new();
        let mut seen = HashSet::new();
        for field in &s.fields {
            if !seen.insert(field.name.clone()) {
                checker.error(
                    field.span,
                    format!(
                        "field `{}` appears more than once in `{}`",
                        field.name, s.name
                    ),
                );
            }
            if let Some(ty) = checker.resolve_type(&field.ty, field.span) {
                if ty.contains_fn() {
                    checker.error(field.span, "a struct field cannot hold a function yet");
                } else {
                    fields.push((field.name.clone(), ty));
                }
            }
        }
        if let Some(info) = checker.structs.get_mut(&s.name) {
            info.fields = fields;
        }
        checker.type_params.clear();
    }
    // Resolve enum payloads now that structs and enums exist.
    for e in &module.enums {
        checker.type_params = e.type_params.iter().cloned().collect();
        let mut variants = Vec::new();
        let mut seen = HashSet::new();
        for v in &e.variants {
            if !seen.insert(v.name.clone()) {
                checker.error(
                    v.span,
                    format!(
                        "variant `{}` appears more than once in `{}`",
                        v.name, e.name
                    ),
                );
            }
            let mut payload = Vec::new();
            for ty in &v.payload {
                if let Some(ty) = checker.resolve_type(ty, v.span) {
                    if ty.contains_fn() {
                        checker.error(v.span, "an enum payload cannot hold a function yet");
                    } else {
                        payload.push(ty);
                    }
                }
            }
            variants.push((v.name.clone(), payload));
        }
        if let Some(info) = checker.enums.get_mut(&e.name) {
            info.variants = variants;
        }
        checker.type_params.clear();
    }

    // Resolve method signatures now that every type exists.
    for s in &module.structs {
        let mut methods = HashMap::new();
        checker.type_params = s.type_params.iter().cloned().collect();
        let fields: HashSet<String> = s.fields.iter().map(|f| f.name.clone()).collect();
        for m in &s.methods {
            if fields.contains(&m.name) {
                checker.error(
                    m.span,
                    format!(
                        "method `{}` has the same name as a field of `{}`",
                        m.name, s.name
                    ),
                );
            }
            let mut params = Vec::new();
            for p in m.params.iter().skip(1) {
                params.push(checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int));
            }
            let ret = checker.resolve_type(&m.ret, m.span).unwrap_or(Type::Unit);
            if methods
                .insert(
                    m.name.clone(),
                    FnSig {
                        params,
                        ret,
                        type_params: Vec::new(),
                    },
                )
                .is_some()
            {
                checker.error(
                    m.span,
                    format!("method `{}` is defined twice on `{}`", m.name, s.name),
                );
            }
        }
        if let Some(info) = checker.structs.get_mut(&s.name) {
            info.methods = methods;
        }
        checker.type_params.clear();
    }
    for e in &module.enums {
        let mut methods = HashMap::new();
        checker.type_params = e.type_params.iter().cloned().collect();
        for m in &e.methods {
            let mut params = Vec::new();
            for p in m.params.iter().skip(1) {
                params.push(checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int));
            }
            let ret = checker.resolve_type(&m.ret, m.span).unwrap_or(Type::Unit);
            if methods
                .insert(
                    m.name.clone(),
                    FnSig {
                        params,
                        ret,
                        type_params: Vec::new(),
                    },
                )
                .is_some()
            {
                checker.error(
                    m.span,
                    format!("method `{}` is defined twice on `{}`", m.name, e.name),
                );
            }
        }
        if let Some(info) = checker.enums.get_mut(&e.name) {
            info.methods = methods;
        }
        checker.type_params.clear();
    }

    // Resolve trait method signatures.
    for t in &module.traits {
        let mut methods = HashMap::new();
        checker.type_params.clear();
        for m in &t.methods {
            let mut params = Vec::new();
            for p in m.params.iter().skip(1) {
                params.push(checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int));
            }
            let ret = checker.resolve_type(&m.ret, m.span).unwrap_or(Type::Unit);
            if methods
                .insert(
                    m.name.clone(),
                    FnSig {
                        params,
                        ret,
                        type_params: Vec::new(),
                    },
                )
                .is_some()
            {
                checker.error(
                    m.span,
                    format!("method `{}` appears twice in trait `{}`", m.name, t.name),
                );
            }
        }
        if let Some(info) = checker.traits.get_mut(&t.name) {
            *info = methods;
        }
    }

    // Validate impls against their trait signatures.
    for imp in &module.impls {
        let Some(trait_methods) = checker.traits.get(&imp.trait_name).cloned() else {
            checker.error(
                imp.span,
                format!("unknown trait `{}`", imp.trait_name),
            );
            continue;
        };
        if !checker.structs.contains_key(&imp.type_name)
            && !checker.enums.contains_key(&imp.type_name)
        {
            checker.error(
                imp.span,
                format!("unknown type `{}` in impl", imp.type_name),
            );
            continue;
        }
        let generic_params = checker
            .structs
            .get(&imp.type_name)
            .map(|info| info.type_params.clone())
            .or_else(|| {
                checker
                    .enums
                    .get(&imp.type_name)
                    .map(|info| info.type_params.clone())
            })
            .unwrap_or_default();
        checker.type_params = generic_params.iter().cloned().collect();
        if checker
            .impls
            .iter()
            .any(|(t, y)| t == &imp.trait_name && y == &imp.type_name)
        {
            checker.error(
                imp.span,
                format!(
                    "`{}` already implements `{}`",
                    imp.type_name, imp.trait_name
                ),
            );
            continue;
        }
        checker
            .impls
            .push((imp.trait_name.clone(), imp.type_name.clone()));
        let mut seen = HashSet::new();
        for m in &imp.methods {
            if !seen.insert(m.name.clone()) {
                checker.error(
                    m.span,
                    format!("method `{}` appears twice in this impl", m.name),
                );
            }
            let Some(expected) = trait_methods.get(&m.name) else {
                checker.error(
                    m.span,
                    format!(
                        "`{}` is not a method of trait `{}`",
                        m.name, imp.trait_name
                    ),
                );
                continue;
            };
            let mut params = Vec::new();
            for p in m.params.iter().skip(1) {
                params.push(checker.resolve_type(&p.ty, p.span).unwrap_or(Type::Int));
            }
            let ret = checker.resolve_type(&m.ret, m.span).unwrap_or(Type::Unit);
            if params != expected.params || ret != expected.ret {
                checker.error(
                    m.span,
                    format!(
                        "signature of `{}` does not match trait `{}`",
                        m.name, imp.trait_name
                    ),
                );
            }
        }
        for name in trait_methods.keys() {
            if !seen.contains(name) {
                checker.error(
                    imp.span,
                    format!(
                        "impl of `{}` is missing method `{name}`",
                        imp.trait_name
                    ),
                );
            }
        }
        checker.type_params.clear();
    }
    checker.check_cycles(&module);

    if require_main && !checker.fns.contains_key("main") {
        checker.error(Span::new(1, 1), "missing entry point `fn main()`");
    }

    // Resolve every call to its canonical builtin name (user functions keep
    // their spelling and shadow builtins). Doing this once keeps codegen, IR
    // and the analysis passes free of alias handling.
    let fn_names: HashSet<String> = module
        .fns
        .iter()
        .map(|f| f.name.clone())
        .chain(module.externs.iter().map(|e| e.name.clone()))
        .chain(
            module
                .structs
                .iter()
                .flat_map(|s| s.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .enums
                .iter()
                .flat_map(|e| e.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .traits
                .iter()
                .flat_map(|t| t.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .impls
                .iter()
                .flat_map(|i| i.methods.iter().map(|m| m.name.clone())),
        )
        .collect();
    for f in &mut module.fns {
        canonicalize_stmts(&mut f.body, &fn_names);
    }
    for s in &mut module.structs {
        for m in &mut s.methods {
            canonicalize_stmts(&mut m.body, &fn_names);
        }
    }
    for e in &mut module.enums {
        for m in &mut e.methods {
            canonicalize_stmts(&mut m.body, &fn_names);
        }
    }
    for imp in &mut module.impls {
        for m in &mut imp.methods {
            canonicalize_stmts(&mut m.body, &fn_names);
        }
    }

    for f in &module.fns {
        checker.check_fn(f);
    }
    for s in &module.structs {
        for m in &s.methods {
            checker.check_method(&s.name, m);
        }
    }
    for e in &module.enums {
        for m in &e.methods {
            checker.check_method(&e.name, m);
        }
    }
    for imp in &module.impls {
        for m in &imp.methods {
            checker.check_method(&imp.type_name, m);
        }
    }

    if checker.errors.is_empty() {
        Ok(Checked {
            module,
            expr_types: checker.types,
            closure_types: checker.closure_types,
            calls: checker.calls,
        })
    } else {
        Err(checker.errors)
    }
}

struct Checker {
    fns: HashMap<String, FnSig>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    traits: HashMap<String, HashMap<String, FnSig>>,
    impls: Vec<(String, String)>,
    type_params: HashSet<String>,
    type_bounds: HashMap<String, Vec<String>>,
    scopes: Vec<HashMap<String, Var>>,
    types: Vec<Type>,
    closure_types: HashMap<u32, (Vec<Type>, Type)>,
    calls: HashMap<u32, CallKind>,
    externs: HashSet<String>,
    errors: Vec<Diag>,
    ret: Type,
    loop_depth: usize,
    main_fn: bool,
    in_closure: bool,
    closure_ret: Option<Type>,
    in_method: bool,
}

impl Checker {
    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(Diag::new(span, message));
    }

    fn resolve_type(&mut self, ty: &Type, span: Span) -> Option<Type> {
        match ty {
            Type::Int | Type::Bool | Type::Str | Type::Float | Type::Json | Type::Unit => {
                Some(ty.clone())
            }
            Type::Param(name) => Some(Type::Param(name.clone())),
            Type::List(inner) => {
                let inner = self.resolve_type(inner, span)?;
                if matches!(inner, Type::Unit) {
                    self.error(span, "a list cannot contain unit values");
                    return None;
                }
                if inner.contains_fn() {
                    self.error(span, "a list cannot hold functions yet");
                    return None;
                }
                Some(Type::List(Box::new(inner)))
            }
            Type::Map(key, value) => {
                let key = self.resolve_type(key, span)?;
                let value = self.resolve_type(value, span)?;
                if !map_key_ok(&key) {
                    self.error(
                        span,
                        format!("map keys must be `int`, `bool` or `string`, found `{key}`"),
                    );
                    return None;
                }
                if value.is_unit() {
                    self.error(span, "a map cannot contain unit values");
                    return None;
                }
                if value.contains_fn() {
                    self.error(span, "a map cannot hold functions yet");
                    return None;
                }
                Some(Type::Map(Box::new(key), Box::new(value)))
            }
            Type::Result(inner) => {
                let inner = self.resolve_type(inner, span)?;
                if inner.contains_fn() {
                    self.error(span, "a Result cannot hold a function yet");
                    return None;
                }
                Some(Type::Result(Box::new(inner)))
            }
            Type::Generic(name, args) => {
                let params = self
                    .structs
                    .get(name)
                    .map(|info| info.type_params.clone())
                    .or_else(|| self.enums.get(name).map(|info| info.type_params.clone()));
                let Some(params) = params else {
                    self.error(span, format!("unknown type `{name}`"));
                    return None;
                };
                let mut resolved = Vec::new();
                for arg in args {
                    match self.resolve_type(arg, span) {
                        Some(ty) if ty.contains_fn() => {
                            self.error(span, "a generic argument cannot be a function yet");
                            return None;
                        }
                        Some(ty) => resolved.push(ty),
                        None => return None,
                    }
                }
                if resolved.len() != params.len() {
                    self.error(
                        span,
                        format!(
                            "`{name}` takes {} type argument(s), found {}",
                            params.len(),
                            resolved.len()
                        ),
                    );
                    return None;
                }
                Some(Type::Generic(name.clone(), resolved))
            }
            Type::Fn(params, ret) => {
                let mut resolved = Vec::new();
                for param in params {
                    let ty = self.resolve_type(param, span)?;
                    if ty.is_unit() {
                        self.error(span, "a function parameter cannot be unit");
                    }
                    resolved.push(ty);
                }
                let ret = self.resolve_type(ret, span)?;
                Some(Type::Fn(resolved, Box::new(ret)))
            }
            Type::Named(name) => {
                if self.type_params.contains(name) {
                    Some(Type::Param(name.clone()))
                } else if self.structs.contains_key(name) || self.enums.contains_key(name) {
                    Some(Type::Named(name.clone()))
                } else {
                    self.error(span, format!("unknown type `{name}`"));
                    None
                }
            }
        }
    }

    fn check_cycles(&mut self, module: &Module) {
        let mut reported = HashSet::new();
        for s in &module.structs {
            let mut visiting = HashSet::new();
            if self.named_has_cycle(&s.name, &mut visiting) && reported.insert(s.name.clone()) {
                self.error(
                    s.span,
                    format!("struct `{}` contains itself by value", s.name),
                );
            }
        }
        for e in &module.enums {
            let mut visiting = HashSet::new();
            if self.named_has_cycle(&e.name, &mut visiting) && reported.insert(e.name.clone()) {
                self.error(
                    e.span,
                    format!("enum `{}` contains itself by value", e.name),
                );
            }
        }
    }

    fn named_has_cycle(&self, name: &str, visiting: &mut HashSet<String>) -> bool {
        if !visiting.insert(name.to_string()) {
            return true;
        }
        if let Some(info) = self.structs.get(name) {
            for (_, ty) in &info.fields {
                if self.type_has_cycle(ty, visiting) {
                    return true;
                }
            }
        } else if let Some(info) = self.enums.get(name) {
            for (_, payload) in &info.variants {
                for ty in payload {
                    if self.type_has_cycle(ty, visiting) {
                        return true;
                    }
                }
            }
        }
        visiting.remove(name);
        false
    }

    /// Lists and maps store their elements on the heap, but `Result[T]` (and an
    /// enum payload) is inline, so a type can contain itself by value.
    fn type_has_cycle(&self, ty: &Type, visiting: &mut HashSet<String>) -> bool {
        match ty {
            Type::Named(name) => self.named_has_cycle(name, visiting),
            Type::Generic(name, args) => {
                self.named_has_cycle(name, visiting)
                    || args.iter().any(|arg| self.type_has_cycle(arg, visiting))
            }
            Type::Result(inner) => self.type_has_cycle(inner, visiting),
            _ => false,
        }
    }

    fn check_fn(&mut self, f: &FnDecl) {
        self.type_params = f.type_params.iter().map(|tp| tp.name.clone()).collect();
        self.type_bounds = f
            .type_params
            .iter()
            .map(|tp| (tp.name.clone(), tp.bounds.clone()))
            .collect();
        self.ret = self.resolve_type(&f.ret, f.span).unwrap_or(Type::Unit);
        self.main_fn = f.name == "main";
        self.in_method = false;
        self.loop_depth = 0;
        self.scopes.clear();
        self.scopes.push(HashMap::new());
        let mut seen = HashMap::new();
        for p in &f.params {
            if seen.insert(p.name.clone(), ()).is_some() {
                self.error(
                    p.span,
                    format!("parameter `{}` appears more than once", p.name),
                );
            }
            let ty = self.resolve_type(&p.ty, p.span).unwrap_or(Type::Int);
            self.scopes
                .last_mut()
                .unwrap()
                .insert(p.name.clone(), Var { ty });
        }
        self.check_contracts(f);
        self.check_stmts(&f.body);
        self.scopes.clear();
        self.type_params.clear();
        self.type_bounds.clear();

        if f.name == "main" {
            if !f.params.is_empty() {
                self.error(f.span, "`main` cannot take parameters yet");
            }
            if !f.type_params.is_empty() {
                self.error(f.span, "`main` cannot be generic");
            }
            // A Rust habit is `fn main() -> i64`. Xuan accepts a declared
            // return type on `main` and discards the value in codegen.
        }
    }

    fn check_contracts(&mut self, f: &FnDecl) {
        for req in &f.requires {
            let ty = self.check_expr(req);
            if ty != Type::Bool {
                self.error(
                    req.span,
                    format!("`requires` contract must be `bool`, found `{ty}`"),
                );
            }
        }
        if !f.ensures.is_empty() {
            let has_result_param = f.params.iter().any(|p| p.name == "result");
            if has_result_param {
                self.error(
                    f.span,
                    "cannot use `ensures` on a function with a parameter named `result`",
                );
            }
            self.scopes.push(HashMap::new());
            if !matches!(self.ret, Type::Unit) && !has_result_param {
                self.scopes.last_mut().unwrap().insert(
                    "result".to_string(),
                    Var {
                        ty: self.ret.clone(),
                    },
                );
            }
            for ens in &f.ensures {
                let ty = self.check_expr(ens);
                if ty != Type::Bool {
                    self.error(
                        ens.span,
                        format!("`ensures` contract must be `bool`, found `{ty}`"),
                    );
                }
            }
            self.scopes.pop();
        }
    }

    fn check_method(&mut self, owner: &str, m: &FnDecl) {
        let owner_params = self
            .structs
            .get(owner)
            .map(|info| info.type_params.clone())
            .or_else(|| self.enums.get(owner).map(|info| info.type_params.clone()))
            .unwrap_or_default();
        self.type_params = owner_params.iter().cloned().collect();
        self.type_bounds.clear();
        let self_ty = if owner_params.is_empty() {
            Type::Named(owner.to_string())
        } else {
            Type::Generic(
                owner.to_string(),
                owner_params
                    .iter()
                    .map(|param| Type::Param(param.clone()))
                    .collect(),
            )
        };
        self.ret = self.resolve_type(&m.ret, m.span).unwrap_or(Type::Unit);
        self.main_fn = false;
        self.in_method = true;
        self.loop_depth = 0;
        self.in_closure = false;
        self.scopes.clear();
        self.scopes.push(HashMap::new());
        let mut seen = HashSet::new();
        for p in &m.params {
            if !seen.insert(p.name.clone()) {
                self.error(
                    p.span,
                    format!("parameter `{}` appears more than once", p.name),
                );
            }
            let ty = if p.name == "self" {
                self_ty.clone()
            } else {
                self.resolve_type(&p.ty, p.span).unwrap_or(Type::Int)
            };
            self.scopes
                .last_mut()
                .unwrap()
                .insert(p.name.clone(), Var { ty });
        }
        self.check_contracts(m);
        self.check_stmts(&m.body);
        self.scopes.clear();
        self.type_params.clear();
        self.in_method = false;
    }

    fn check_stmts(&mut self, stmts: &[Stmt]) {
        // Locals are function-scoped. A declaration of a name that already
        // exists is an assignment, so a loop body cannot accidentally shadow
        // an accumulator.
        for s in stmts {
            self.check_stmt(s);
        }
    }

    fn check_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                name,
                mutable: _,
                ty,
                init,
            } => {
                if self.in_method && name == "self" {
                    self.error(stmt.span, "cannot redeclare `self`; assign to `self.field`");
                }
                let init_ty = self.check_expr(init);
                let final_ty = match ty {
                    Some(ann) => match self.resolve_type(ann, stmt.span) {
                        Some(ann_ty) => {
                            // `设 xs: [串] = []` and `设 m: {串: 整} = {}` are
                            // unambiguous from the annotation; an empty literal
                            // otherwise defaults to `[int]` / `{string: int}`.
                            let empty_list_ok = is_empty_list(init)
                                && matches!(ann_ty, Type::List(_))
                                && init_ty == Type::List(Box::new(Type::Int));
                            let empty_map_ok = is_empty_map(init)
                                && matches!(ann_ty, Type::Map(_, _))
                                && matches!(init_ty, Type::Map(_, _));
                            if !fits(&ann_ty, &init_ty) && !empty_list_ok && !empty_map_ok {
                                self.error(
                                    init.span,
                                    format!(
                                        "`{name}` is declared as `{ann_ty}` but its value is `{init_ty}`"
                                    ),
                                );
                            }
                            if empty_list_ok || empty_map_ok {
                                self.set_type(init, ann_ty.clone());
                            }
                            ann_ty
                        }
                        None => init_ty,
                    },
                    None => init_ty,
                };
                if final_ty.is_unit() {
                    self.error(
                        init.span,
                        format!("`{name}` cannot be bound to a unit value"),
                    );
                }
                if let Some(existing) = self.lookup(name) {
                    if existing.ty != final_ty {
                        self.error(
                            init.span,
                            format!(
                                "`{name}` is already `{}`, but this declaration is `{final_ty}`",
                                existing.ty
                            ),
                        );
                    }
                } else {
                    self.scopes.last_mut().unwrap().insert(
                        name.clone(),
                        Var {
                            ty: final_ty,
                        },
                    );
                }
            }
            StmtKind::Set { target, value } => {
                let value_ty = self.check_expr(value);
                let target_ty = self.check_expr(target);
                if !matches!(
                    target.kind,
                    ExprKind::Var(_) | ExprKind::Field(_, _) | ExprKind::Index(_, _)
                ) {
                    self.error(
                        target.span,
                        "assignment target must be a variable, field or element",
                    );
                }
                if let Some(name) = root_var(target) {
                    if self.in_method
                        && name == "self"
                        && matches!(&target.kind, ExprKind::Var(_))
                    {
                        self.error(
                            target.span,
                            "cannot assign to `self`; assign to a field instead",
                        );
                    }
                    if self.lookup(name).is_none() {
                        self.error(target.span, format!("unknown variable `{name}`"));
                    }
                }
                let empty_list_ok = is_empty_list(value)
                    && matches!(target_ty, Type::List(_))
                    && value_ty == Type::List(Box::new(Type::Int));
                let empty_map_ok = is_empty_map(value)
                    && matches!(target_ty, Type::Map(_, _))
                    && matches!(value_ty, Type::Map(_, _));
                if !fits(&target_ty, &value_ty) && !empty_list_ok && !empty_map_ok {
                    self.error(
                        value.span,
                        format!("cannot assign `{value_ty}` to `{target_ty}`"),
                    );
                }
                if empty_list_ok || empty_map_ok {
                    self.set_type(value, target_ty);
                }
                // `m["a"]["b"] = 1` would insert into a temporary clone; the
                // read of a map entry yields a value. Require a real place.
                if let ExprKind::Index(base, _) = &target.kind {
                    if matches!(self.expr_type(base), Type::Map(_, _))
                        && !matches!(base.kind, ExprKind::Var(_) | ExprKind::Field(_, _))
                    {
                        self.error(
                            base.span,
                            "assign a map through a variable or field, not a temporary copy",
                        );
                    }
                }
            }
            StmtKind::If {
                cond,
                then_body,
                else_body,
            } => {
                self.expect_bool(cond, "if condition");
                self.check_stmts(then_body);
                if let Some(branch) = else_body {
                    match branch {
                        ElseBranch::Else(body) => self.check_stmts(body),
                        ElseBranch::ElseIf(s) => self.check_stmt(s),
                    }
                }
            }
            StmtKind::While { cond, body } => {
                self.expect_bool(cond, "while condition");
                self.loop_depth += 1;
                self.check_stmts(body);
                self.loop_depth -= 1;
            }
            StmtKind::For {
                var,
                start,
                end,
                inclusive: _,
                body,
            } => {
                let start_ty = self.check_expr(start);
                let end_ty = self.check_expr(end);
                if start_ty != Type::Int {
                    self.error(
                        start.span,
                        format!("range start must be `int`, found `{start_ty}`"),
                    );
                }
                if end_ty != Type::Int {
                    self.error(
                        end.span,
                        format!("range end must be `int`, found `{end_ty}`"),
                    );
                }
                self.scopes.last_mut().unwrap().insert(
                    var.clone(),
                    Var {
                        ty: Type::Int,
                    },
                );
                self.loop_depth += 1;
                self.check_stmts(body);
                self.loop_depth -= 1;
            }
            StmtKind::ForEach {
                var,
                var2,
                iterable,
                body,
            } => {
                let iter_ty = self.check_expr(iterable);
                let (first_ty, second_ty) = match &iter_ty {
                    Type::Map(key, value) => ((**key).clone(), Some((**value).clone())),
                    Type::List(inner) => ((**inner).clone(), None),
                    Type::Str => (Type::Str, None),
                    _ => {
                        self.error(
                            iterable.span,
                            format!(
                                "cannot iterate `{iter_ty}`; expected a list, `string` or map"
                            ),
                        );
                        (Type::Int, None)
                    }
                };
                self.scopes
                    .last_mut()
                    .unwrap()
                    .insert(var.clone(), Var { ty: first_ty });
                if let Some(v2) = var2 {
                    if v2 == var {
                        self.error(stmt.span, "loop variables must have different names");
                    }
                    match second_ty {
                        Some(value_ty) => {
                            self.scopes
                                .last_mut()
                                .unwrap()
                                .insert(v2.clone(), Var { ty: value_ty });
                        }
                        None => {
                            self.error(
                                stmt.span,
                                "a second loop variable is only valid over a map",
                            );
                            self.scopes.last_mut().unwrap().insert(
                                v2.clone(),
                                Var {
                                    ty: Type::Int,
                                },
                            );
                        }
                    }
                }
                self.loop_depth += 1;
                self.check_stmts(body);
                self.loop_depth -= 1;
            }
            StmtKind::Match { scrutinee, arms } => {
                let ty = self.check_expr(scrutinee);
                let (enum_name, subst) = match &ty {
                    Type::Named(name) if self.enums.contains_key(name) => {
                        (name.clone(), HashMap::new())
                    }
                    Type::Generic(name, args) if self.enums.contains_key(name) => {
                        let params = self
                            .enums
                            .get(name)
                            .map(|info| info.type_params.clone())
                            .unwrap_or_default();
                        let subst = params
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        (name.clone(), subst)
                    }
                    Type::Named(_) | Type::Generic(_, _) => {
                        self.error(
                            scrutinee.span,
                            format!("`match` needs an enum, found struct `{ty}`"),
                        );
                        return;
                    }
                    other => {
                        self.error(
                            scrutinee.span,
                            format!("`match` needs an enum, found `{other}`"),
                        );
                        return;
                    }
                };
                let Some(info) = self.enums.get(&enum_name).cloned() else {
                    return;
                };
                if arms.is_empty() {
                    self.error(stmt.span, "`match` needs at least one arm");
                    return;
                }
                let mut covered: HashSet<String> = HashSet::new();
                let mut wildcard = false;
                for arm in arms {
                    match &arm.pattern {
                        Pattern::Wildcard => {
                            wildcard = true;
                            self.scopes.push(HashMap::new());
                            self.check_stmts(&arm.body);
                            self.scopes.pop();
                        }
                        Pattern::Variant {
                            enum_name: qualifier,
                            variant,
                            binds,
                        } => {
                            if let Some(qualifier) = qualifier {
                                if qualifier != &enum_name {
                                    self.error(
                                        arm.span,
                                        format!(
                                            "pattern uses enum `{qualifier}`, but `match` is on `{enum_name}`"
                                        ),
                                    );
                                }
                            }
                            let Some((_, payload)) = info
                                .variants
                                .iter()
                                .find(|(name, _)| name == variant)
                                .cloned()
                            else {
                                self.error(
                                    arm.span,
                                    format!("enum `{enum_name}` has no variant `{variant}`"),
                                );
                                self.scopes.push(HashMap::new());
                                self.check_stmts(&arm.body);
                                self.scopes.pop();
                                continue;
                            };
                            if binds.len() != payload.len() {
                                self.error(
                                    arm.span,
                                    format!(
                                        "variant `{variant}` has {} value(s), but the pattern binds {}",
                                        payload.len(),
                                        binds.len()
                                    ),
                                );
                            }
                            let payload: Vec<Type> = payload
                                .iter()
                                .map(|ty| apply_subst(ty, &subst))
                                .collect();
                            if !covered.insert(variant.clone()) {
                                self.error(
                                    arm.span,
                                    format!("variant `{variant}` is matched more than once"),
                                );
                            }
                            self.scopes.push(HashMap::new());
                            for (i, bind) in binds.iter().enumerate() {
                                if bind == "_" {
                                    continue;
                                }
                                let bind_ty = payload.get(i).cloned().unwrap_or(Type::Int);
                                self.scopes
                                    .last_mut()
                                    .unwrap()
                                    .insert(bind.clone(), Var { ty: bind_ty });
                            }
                            self.check_stmts(&arm.body);
                            self.scopes.pop();
                        }
                    }
                }
                if !wildcard {
                    for (variant, _) in &info.variants {
                        if !covered.contains(variant) {
                            self.error(
                                stmt.span,
                                format!(
                                    "`match` is missing variant `{enum_name}::{variant}`"
                                ),
                            );
                            break;
                        }
                    }
                }
            }
            StmtKind::Return(value) => {
                if self.in_closure {
                    // `return` inside a closure returns from the closure; verify
                    // all return statements agree with the declared or inferred
                    // closure return type instead of letting mismatches leak to rustc.
                    let actual_ty = match value {
                        Some(e) => self.check_expr(e),
                        None => Type::Unit,
                    };
                    if let Some(expected) = self.closure_ret.clone() {
                        if !fits(&expected, &actual_ty) {
                            let span = value.as_ref().map(|e| e.span).unwrap_or(stmt.span);
                            self.error(
                                span,
                                format!("returning `{actual_ty}` from a closure returning `{expected}`"),
                            );
                        }
                    } else {
                        self.closure_ret = Some(actual_ty);
                    }
                    return;
                }
                if self.main_fn {
                    // `main` is an entry point, not a value-producing function.
                    // Accept `return e` and discard `e` in codegen.
                    if let Some(e) = value {
                        self.check_expr(e);
                    }
                    return;
                }
                let ret = self.ret.clone();
                match (value, &ret) {
                    (None, Type::Unit) => {}
                    (Some(e), ret) => {
                        let ty = self.check_expr(e);
                        if ret.is_unit() {
                            self.error(
                                stmt.span,
                                "this function returns no value, but `return` has one",
                            );
                        } else if !fits(ret, &ty) {
                            self.error(
                                e.span,
                                format!("returning `{ty}` from a function declared `{ret}`"),
                            );
                        }
                    }
                    (None, ret) => {
                        self.error(
                            stmt.span,
                            format!("this function must return a value of type `{ret}`"),
                        );
                    }
                }
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.error(stmt.span, "`break` is only valid inside a loop");
                }
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.error(stmt.span, "`continue` is only valid inside a loop");
                }
            }
            StmtKind::Print(value) => {
                let ty = self.check_expr(value);
                if ty.is_unit() {
                    self.error(value.span, "cannot print a unit value");
                } else if matches!(ty, Type::Fn(_, _)) {
                    self.error(value.span, "cannot print a function value");
                }
            }
            StmtKind::ExprStmt(expr) => {
                self.check_expr(expr);
            }
        }
    }

    fn expect_args(&mut self, expr: &Expr, name: &str, arg_types: &[Type], n: usize) {
        if arg_types.len() != n {
            self.error(
                expr.span,
                format!("`{name}` takes exactly {n} argument(s)"),
            );
        }
    }

    /// Accept both `json_as_int(j)` and the convenient `json_as_int(j, path)`,
    /// which is sugar for `json_as_int(json_path(j, path))`.
    fn check_json_scalar_args(
        &mut self,
        expr: &Expr,
        name: &str,
        arg_types: &[Type],
        args: &[Expr],
    ) {
        match arg_types.len() {
            1 => {
                if arg_types[0] != Type::Json {
                    self.error(args[0].span, format!("`{name}` needs a `Json` value"));
                }
            }
            2 => {
                if arg_types[0] != Type::Json || arg_types[1] != Type::Str {
                    self.error(
                        args[0].span,
                        format!("`{name}` needs a `Json` value and a `string` path"),
                    );
                }
            }
            _ => self.error(
                expr.span,
                format!("`{name}` takes a `Json` value and an optional `string` path"),
            ),
        }
    }

    fn check_json_decode(&mut self, expr: &Expr, args: &[Expr]) -> Type {
        self.calls
            .insert(expr.id, CallKind::Builtin("json_decode".to_string()));
        let unit = Type::Result(Box::new(Type::Unit));
        if args.len() != 2 {
            self.error(
                expr.span,
                "`解JSON为` takes a struct or [struct] type and a `string`",
            );
            return unit;
        }
        let target = match &args[0].kind {
            ExprKind::Var(name) => Type::Named(name.clone()),
            ExprKind::List(items) if items.len() == 1 => match &items[0].kind {
                ExprKind::Var(name) => Type::List(Box::new(Type::Named(name.clone()))),
                _ => {
                    self.error(args[0].span, "`解JSON为` needs a struct or [struct] type");
                    return unit;
                }
            },
            _ => {
                self.error(args[0].span, "`解JSON为` needs a struct or [struct] type");
                return unit;
            }
        };
        let struct_name = match &target {
            Type::Named(name) => name.clone(),
            Type::List(inner) => match &**inner {
                Type::Named(name) => name.clone(),
                _ => {
                    self.error(args[0].span, "`解JSON为` needs a struct or [struct] type");
                    return unit;
                }
            },
            _ => {
                self.error(args[0].span, "`解JSON为` needs a struct or [struct] type");
                return unit;
            }
        };
        let Some(info) = self.structs.get(&struct_name).cloned() else {
            self.error(
                args[0].span,
                format!("`解JSON为` needs a struct type, found `{struct_name}`"),
            );
            return unit;
        };
        for (field, ty) in &info.fields {
            if !matches!(ty, Type::Int | Type::Float | Type::Str | Type::Bool) {
                self.error(
                    args[0].span,
                    format!("`解JSON为` cannot decode field `{field}` of type `{ty}`"),
                );
            }
        }
        let got = self.check_expr(&args[1]);
        if got != Type::Str {
            self.error(args[1].span, "`解JSON为` needs a `string`");
        }
        Type::Result(Box::new(target))
    }

    fn map_parts(&mut self, ty: &Type, span: Span, name: &str) -> (Type, Type) {
        match ty {
            Type::Map(key, value) => ((**key).clone(), (**value).clone()),
            _ => {
                self.error(span, format!("`{name}` needs a map, found `{ty}`"));
                (Type::Str, Type::Int)
            }
        }
    }

    fn result_inner(&mut self, ty: &Type, span: Span, name: &str) -> Type {
        match ty {
            Type::Result(inner) => (**inner).clone(),
            _ => {
                self.error(span, format!("`{name}` needs a `Result`, found `{ty}`"));
                Type::Int
            }
        }
    }

    fn unify_part(&mut self, slot: &mut Option<Type>, ty: Type, span: Span, what: &str) {
        if let Some(prev) = slot.clone() {
            if prev == ty || fits(&prev, &ty) {
                return;
            }
            if fits(&ty, &prev) {
                *slot = Some(ty);
                return;
            }
            self.error(
                span,
                format!("map {what} must share one type, found `{prev}` and `{ty}`"),
            );
        } else {
            *slot = Some(ty);
        }
    }

    fn expect_bool(&mut self, expr: &Expr, what: &str) {
        let ty = self.check_expr(expr);
        if ty != Type::Bool {
            self.error(expr.span, format!("{what} must be `bool`, found `{ty}`"));
        }
    }

    fn lookup(&self, name: &str) -> Option<Var> {
        self.scopes.iter().rev().find_map(|s| s.get(name).cloned())
    }

    /// An unqualified variant name (`New`, `Paid(2)`) resolves only when exactly
    /// one enum declares it, so an ordinary variable/function still wins.
    fn find_variant(&self, name: &str) -> Option<(String, Vec<Type>, usize)> {
        let mut found = None;
        for (enum_name, info) in &self.enums {
            if let Some((_, payload)) = info.variants.iter().find(|(v, _)| v == name) {
                if found.is_some() {
                    return None;
                }
                found = Some((enum_name.clone(), payload.clone(), info.type_params.len()));
            }
        }
        found
    }

    fn expr_type(&self, expr: &Expr) -> Type {
        self.types
            .get(expr.id as usize)
            .cloned()
            .unwrap_or(Type::Unit)
    }

    fn set_type(&mut self, expr: &Expr, ty: Type) -> Type {
        let idx = expr.id as usize;
        if self.types.len() <= idx {
            self.types.resize(idx + 1, Type::Unit);
        }
        self.types[idx] = ty.clone();
        ty
    }

    fn check_expr(&mut self, expr: &Expr) -> Type {
        let ty = match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::Str(_) => Type::Str,
            ExprKind::Var(name) => match self.lookup(name) {
                Some(v) => v.ty,
                None => {
                    if let Some((enum_name, payload, type_params)) = self.find_variant(name) {
                        if payload.is_empty() && type_params == 0 {
                            self.calls.insert(
                                expr.id,
                                CallKind::EnumVariant(enum_name.clone(), name.to_string()),
                            );
                            return self.set_type(expr, Type::Named(enum_name));
                        }
                    }
                    if let Some(sig) = self.fns.get(name).cloned() {
                        if self.externs.contains(name) {
                            self.error(
                                expr.span,
                                format!("extern function `{name}` cannot be used as a value"),
                            );
                            Type::Int
                        } else if !sig.type_params.is_empty() {
                            self.error(
                                expr.span,
                                format!("generic function `{name}` must be called"),
                            );
                            Type::Int
                        } else {
                            Type::Fn(sig.params, Box::new(sig.ret))
                        }
                    } else {
                        self.error(expr.span, format!("unknown variable `{name}`"));
                        Type::Int
                    }
                }
            },
            ExprKind::List(items) => {
                let mut elem: Option<Type> = None;
                for item in items {
                    let item_ty = self.check_expr(item);
                    if item_ty.is_unit() {
                        self.error(item.span, "a list element cannot be a unit value");
                        continue;
                    }
                    if let Some(prev) = elem.clone() {
                        if prev != item_ty {
                            if fits(&prev, &item_ty) {
                                // `err(...)` joins a list of `Result[T]`.
                            } else if fits(&item_ty, &prev) {
                                elem = Some(item_ty);
                            } else {
                                self.error(
                                    item.span,
                                    format!(
                                        "list elements must share one type, found `{prev}` and `{item_ty}`"
                                    ),
                                );
                            }
                        }
                    } else {
                        elem = Some(item_ty);
                    }
                }
                Type::List(Box::new(elem.unwrap_or(Type::Int)))
            }
            ExprKind::MapLit(pairs) => {
                let mut key_ty: Option<Type> = None;
                let mut value_ty: Option<Type> = None;
                for (key, value) in pairs {
                    let kty = self.check_expr(key);
                    let vty = self.check_expr(value);
                    if !map_key_ok(&kty) {
                        self.error(
                            key.span,
                            format!(
                                "map keys must be `int`, `bool` or `string`, found `{kty}`"
                            ),
                        );
                    }
                    if vty.is_unit() {
                        self.error(value.span, "a map value cannot be a unit value");
                    }
                    self.unify_part(&mut key_ty, kty, key.span, "keys");
                    self.unify_part(&mut value_ty, vty, value.span, "values");
                }
                Type::Map(
                    Box::new(key_ty.unwrap_or(Type::Str)),
                    Box::new(value_ty.unwrap_or(Type::Int)),
                )
            }
            ExprKind::Index(list, index) => {
                let list_ty = self.check_expr(list);
                let index_ty = self.check_expr(index);
                match &list_ty {
                    Type::List(inner) => {
                        if index_ty != Type::Int {
                            self.error(
                                index.span,
                                format!("list index must be `int`, found `{index_ty}`"),
                            );
                        }
                        (**inner).clone()
                    }
                    Type::Str => {
                        if index_ty != Type::Int {
                            self.error(
                                index.span,
                                format!("string index must be `int`, found `{index_ty}`"),
                            );
                        }
                        Type::Str
                    }
                    Type::Map(key, value) => {
                        if !fits(key, &index_ty) {
                            self.error(
                                index.span,
                                format!("map key must be `{key}`, found `{index_ty}`"),
                            );
                        }
                        (**value).clone()
                    }
                    _ => {
                        self.error(
                            list.span,
                            format!("cannot index `{list_ty}`; expected a list, map or string"),
                        );
                        Type::Int
                    }
                }
            }
            ExprKind::Slice {
                object,
                start,
                end,
                inclusive: _,
            } => {
                let object_ty = self.check_expr(object);
                let start_ty = self.check_expr(start);
                let end_ty = self.check_expr(end);
                if start_ty != Type::Int {
                    self.error(
                        start.span,
                        format!("slice start must be `int`, found `{start_ty}`"),
                    );
                }
                if end_ty != Type::Int {
                    self.error(
                        end.span,
                        format!("slice end must be `int`, found `{end_ty}`"),
                    );
                }
                match &object_ty {
                    Type::Str => Type::Str,
                    Type::List(inner) => Type::List(inner.clone()),
                    other => {
                        self.error(
                            object.span,
                            format!("cannot slice `{other}`; expected a string or list"),
                        );
                        Type::Int
                    }
                }
            }
            ExprKind::Field(object, field) => {
                // `Order.New` is a natural variant spelling; resolve it before
                // struct field access.
                if let ExprKind::Var(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if let Some((_, payload)) =
                            info.variants.iter().find(|(v, _)| v == field)
                        {
                            if payload.is_empty() {
                                self.calls.insert(
                                    expr.id,
                                    CallKind::EnumVariant(
                                        enum_name.clone(),
                                        field.clone(),
                                    ),
                                );
                                return self.set_type(
                                    expr,
                                    if info.type_params.is_empty() {
                                        Type::Named(enum_name.clone())
                                    } else {
                                        Type::Int
                                    },
                                );
                            }
                        }
                    }
                }
                let object_ty = self.check_expr(object);
                match &object_ty {
                    Type::Named(name) => {
                        if self.enums.contains_key(name) {
                            self.error(
                                expr.span,
                                format!("enum `{name}` has no fields; use `match`"),
                            );
                            return self.set_type(expr, Type::Int);
                        }
                        let field_ty = self
                            .structs
                            .get(name)
                            .and_then(|info| info.field(field))
                            .cloned();
                        match field_ty {
                            Some(ty) => ty,
                            None => {
                                self.error(
                                    expr.span,
                                    format!("struct `{name}` has no field `{field}`"),
                                );
                                Type::Int
                            }
                        }
                    }
                    Type::Generic(name, args) => {
                        if self.enums.contains_key(name) {
                            self.error(
                                expr.span,
                                format!("enum `{name}` has no fields; use `match`"),
                            );
                            return self.set_type(expr, Type::Int);
                        }
                        if let Some(info) = self.structs.get(name).cloned() {
                            let subst: HashMap<String, Type> = info
                                .type_params
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            match info.field(field) {
                                Some(ty) => apply_subst(ty, &subst),
                                None => {
                                    self.error(
                                        expr.span,
                                        format!("struct `{name}` has no field `{field}`"),
                                    );
                                    Type::Int
                                }
                            }
                        } else {
                            self.error(expr.span, format!("unknown type `{name}`"));
                            Type::Int
                        }
                    }
                    _ => {
                        self.error(
                            object.span,
                            format!("field access needs a struct, found `{object_ty}`"),
                        );
                        Type::Int
                    }
                }
            }
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            } => {
                let info = self.structs.get(name).cloned();
                let Some(info) = info else {
                    self.error(expr.span, format!("unknown struct `{name}`"));
                    for (_, value) in fields {
                        self.check_expr(value);
                    }
                    return self.set_type(expr, Type::Int);
                };
                let mut subst: HashMap<String, Type> = HashMap::new();
                let explicit = !type_args.is_empty();
                if explicit {
                    let mut given = Vec::new();
                    for arg in type_args {
                        given.push(self.resolve_type(arg, expr.span).unwrap_or(Type::Int));
                    }
                    if given.len() != info.type_params.len() {
                        self.error(
                            expr.span,
                            format!(
                                "`{name}` takes {} type argument(s), found {}",
                                info.type_params.len(),
                                given.len()
                            ),
                        );
                        for (_, value) in fields {
                            self.check_expr(value);
                        }
                        return self.set_type(expr, Type::Named(name.clone()));
                    }
                    for (param, arg) in info.type_params.iter().zip(given.iter()) {
                        subst.insert(param.clone(), arg.clone());
                    }
                }
                let mut seen = HashSet::new();
                for (field, value) in fields {
                    if !seen.insert(field.clone()) {
                        self.error(value.span, format!("field `{field}` is set more than once"));
                    }
                    let value_ty = self.check_expr(value);
                    match info.field(field) {
                        Some(expected) => {
                            if explicit {
                                let expected = apply_subst(expected, &subst);
                                if !fits(&expected, &value_ty) {
                                    self.error(
                                        value.span,
                                        format!(
                                            "field `{field}` of `{name}` must be `{expected}`, found `{value_ty}`"
                                        ),
                                    );
                                }
                            } else if !unify(expected, &value_ty, &mut subst) {
                                self.error(
                                    value.span,
                                    format!(
                                        "field `{field}` of `{name}` must be `{expected}`, found `{value_ty}`"
                                    ),
                                );
                            }
                        }
                        None => self.error(
                            value.span,
                            format!("struct `{name}` has no field `{field}`"),
                        ),
                    }
                }
                for (field, _) in &info.fields {
                    if !seen.contains(field) {
                        self.error(
                            expr.span,
                            format!("missing field `{field}` for struct `{name}`"),
                        );
                    }
                }
                let mut given = Vec::new();
                for param in &info.type_params {
                    match subst.get(param) {
                        Some(ty) => given.push(ty.clone()),
                        None => {
                            self.error(
                                expr.span,
                                format!(
                                    "cannot infer type parameter `{param}`; write `{name}::<...>`"
                                ),
                            );
                            given.push(Type::Int);
                        }
                    }
                }
                if given.is_empty() {
                    Type::Named(name.clone())
                } else {
                    Type::Generic(name.clone(), given)
                }
            }
            ExprKind::EnumLit {
                enum_name,
                type_args,
                variant,
                args,
            } => {
                let Some(info) = self.enums.get(enum_name).cloned() else {
                    self.error(expr.span, format!("unknown enum `{enum_name}`"));
                    for arg in args {
                        self.check_expr(arg);
                    }
                    return self.set_type(expr, Type::Int);
                };
                let Some((_, payload)) = info
                    .variants
                    .iter()
                    .find(|(name, _)| name == variant)
                    .cloned()
                else {
                    self.error(
                        expr.span,
                        format!("enum `{enum_name}` has no variant `{variant}`"),
                    );
                    for arg in args {
                        self.check_expr(arg);
                    }
                    return self.set_type(
                        expr,
                        if info.type_params.is_empty() {
                            Type::Named(enum_name.clone())
                        } else {
                            Type::Int
                        },
                    );
                };
                let mut subst: HashMap<String, Type> = HashMap::new();
                let explicit = !type_args.is_empty();
                if explicit {
                    let mut given = Vec::new();
                    for arg in type_args {
                        given.push(self.resolve_type(arg, expr.span).unwrap_or(Type::Int));
                    }
                    if given.len() != info.type_params.len() {
                        self.error(
                            expr.span,
                            format!(
                                "`{enum_name}` takes {} type argument(s), found {}",
                                info.type_params.len(),
                                given.len()
                            ),
                        );
                        for arg in args {
                            self.check_expr(arg);
                        }
                        return self.set_type(expr, Type::Named(enum_name.clone()));
                    }
                    for (param, arg) in info.type_params.iter().zip(given.iter()) {
                        subst.insert(param.clone(), arg.clone());
                    }
                }
                if payload.len() != args.len() {
                    self.error(
                        expr.span,
                        format!(
                            "variant `{enum_name}::{variant}` takes {} value(s), found {}",
                            payload.len(),
                            args.len()
                        ),
                    );
                }
                for (i, arg) in args.iter().enumerate() {
                    let got = self.check_expr(arg);
                    if let Some(expected) = payload.get(i) {
                        if explicit {
                            let expected = apply_subst(expected, &subst);
                            if !fits(&expected, &got) {
                                self.error(
                                    arg.span,
                                    format!(
                                        "`{enum_name}::{variant}` value {} must be `{expected}`, found `{got}`",
                                        i + 1
                                    ),
                                );
                            }
                        } else if !unify(expected, &got, &mut subst) {
                            self.error(
                                arg.span,
                                format!(
                                    "`{enum_name}::{variant}` value {} must be `{expected}`, found `{got}`",
                                    i + 1
                                ),
                            );
                        }
                    }
                }
                let mut given = Vec::new();
                for param in &info.type_params {
                    match subst.get(param) {
                        Some(ty) => given.push(ty.clone()),
                        None => {
                            self.error(
                                expr.span,
                                format!(
                                    "cannot infer type parameter `{param}`; write `{enum_name}::<...>::{variant}`"
                                ),
                            );
                            given.push(Type::Int);
                        }
                    }
                }
                if given.is_empty() {
                    Type::Named(enum_name.clone())
                } else {
                    Type::Generic(enum_name.clone(), given)
                }
            }
            ExprKind::Unary(op, inner) => {
                let inner_ty = self.check_expr(inner);
                match op {
                    UnOp::Not => {
                        if inner_ty != Type::Bool {
                            self.error(inner.span, format!("`!` needs `bool`, found `{inner_ty}`"));
                        }
                        Type::Bool
                    }
                    UnOp::Neg => {
                        if inner_ty != Type::Int && inner_ty != Type::Float {
                            self.error(
                                inner.span,
                                format!(
                                    "unary `-` needs `int` or `float`, found `{inner_ty}`"
                                ),
                            );
                        }
                        inner_ty
                    }
                }
            }
            ExprKind::Binary(op, l, r) => {
                let lt = self.check_expr(l);
                let rt = self.check_expr(r);
                match op {
                    BinOp::And | BinOp::Or => {
                        if lt != Type::Bool || rt != Type::Bool {
                            self.error(
                                expr.span,
                                format!(
                                    "`{}` needs two `bool` operands, found `{lt}` and `{rt}`",
                                    op.symbol()
                                ),
                            );
                        }
                        Type::Bool
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if lt != rt {
                            self.error(
                                expr.span,
                                format!(
                                    "cannot compare `{lt}` with `{rt}` using `{}`",
                                    op.symbol()
                                ),
                            );
                        } else {
                            let comparable = lt.is_scalar()
                                || lt == Type::Json
                                || matches!(&lt, Type::Named(name) if self.structs.contains_key(name) || self.enums.contains_key(name))
                                || matches!(&lt, Type::Generic(name, _) if self.structs.contains_key(name) || self.enums.contains_key(name))
                                || matches!((&lt, &rt), (Type::Param(a), Type::Param(b)) if a == b);
                            if !comparable {
                                self.error(
                                    expr.span,
                                    format!("cannot compare values of type `{lt}` yet"),
                                );
                            }
                        }
                        Type::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        let numeric = (lt == Type::Int && rt == Type::Int)
                            || (lt == Type::Float && rt == Type::Float)
                            || (lt == Type::Str && rt == Type::Str);
                        if !numeric {
                            self.error(
                                expr.span,
                                format!(
                                    "`{}` needs two `int`, two `float` or two `string` operands, found `{lt}` and `{rt}`",
                                    op.symbol()
                                ),
                            );
                        }
                        Type::Bool
                    }
                    BinOp::Add => {
                        if lt == Type::Str && rt == Type::Str {
                            Type::Str
                        } else if let (Type::List(a), Type::List(b)) = (&lt, &rt) {
                            if fits(a, b) || fits(b, a) {
                                Type::List(a.clone())
                            } else {
                                self.error(
                                    expr.span,
                                    format!(
                                        "`+` needs two lists with the same element type, found `{lt}` and `{rt}`"
                                    ),
                                );
                                Type::List(a.clone())
                            }
                        } else if lt == Type::Int && rt == Type::Int {
                            Type::Int
                        } else if lt == Type::Float && rt == Type::Float {
                            Type::Float
                        } else {
                            self.error(
                                expr.span,
                                format!(
                                    "`+` needs two `int`, two `float` or two `string` operands, found `{lt}` and `{rt}`"
                                ),
                            );
                            Type::Int
                        }
                    }
                    BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        // Subtracting two one-character strings yields the
                        // code-point difference. This is the natural way an AI
                        // writes `c - "0"` when parsing a digit.
                        if *op == BinOp::Sub && lt == Type::Str && rt == Type::Str {
                            return Type::Int;
                        }
                        let ints = lt == Type::Int && rt == Type::Int;
                        let floats = lt == Type::Float && rt == Type::Float;
                        if !ints && !floats {
                            self.error(
                                expr.span,
                                format!(
                                    "`{}` needs two `int` or two `float` operands, found `{lt}` and `{rt}`",
                                    op.symbol()
                                ),
                            );
                        }
                        if floats {
                            Type::Float
                        } else {
                            Type::Int
                        }
                    }
                }
            }
            ExprKind::Call(name, args) => self.check_call(expr, name, args),
            ExprKind::Closure { params, .. } => {
                if params.iter().any(|(_, ty)| ty.is_none()) {
                    self.error(
                        expr.span,
                        "annotate closure parameters, or use the closure with `map`, `filter` or `reduce`",
                    );
                    Type::Int
                } else {
                    let mut expected = Vec::new();
                    for (_, annotation) in params {
                        let ty = annotation
                            .as_ref()
                            .and_then(|ty| self.resolve_type(ty, expr.span))
                            .unwrap_or(Type::Int);
                        expected.push(ty);
                    }
                    let ret = self.check_closure(expr, &expected);
                    Type::Fn(expected, Box::new(ret))
                }
            }
            ExprKind::Propagate(inner) => {
                if self.in_closure {
                    self.error(expr.span, "`?` cannot be used inside a closure");
                }
                let inner_ty = self.check_expr(inner);
                match inner_ty {
                    Type::Result(ok) => {
                        if self.main_fn {
                            if !matches!(self.ret, Type::Result(_)) {
                                self.errors.push(
                                    Diag::new(
                                        expr.span,
                                        "`?` in `main` needs `fn main() -> Result[...]`",
                                    )
                                    .with_hint(
                                        "declare the return type, or use `unwrap`/`unwrap_or`",
                                    ),
                                );
                            }
                        } else if !matches!(self.ret, Type::Result(_)) {
                            self.errors.push(
                                Diag::new(
                                    expr.span,
                                    "the `?` operator needs a function returning `Result[...]`",
                                )
                                .with_hint("change the return type or use `unwrap_or`"),
                            );
                        }
                        *ok
                    }
                    other => {
                        self.error(
                            expr.span,
                            format!("`?` needs a `Result`, found `{other}`"),
                        );
                        Type::Int
                    }
                }
            }
        };
        self.set_type(expr, ty)
    }

    fn check_call(&mut self, expr: &Expr, name: &str, args: &[Expr]) -> Type {
        if !self.fns.contains_key(name)
            && crate::lang::canonical_builtin(name) == Some("json_decode")
        {
            return self.check_json_decode(expr, args);
        }
        // A local value of function type shadows methods, functions and
        // builtins.
        if let Some(var) = self.lookup(name) {
            if let Type::Fn(params, ret) = var.ty {
                let mut arg_types = Vec::new();
                for arg in args {
                    arg_types.push(self.check_expr(arg));
                }
                if params.len() != args.len() {
                    self.error(
                        expr.span,
                        format!(
                            "`{name}` takes {} argument(s), found {}",
                            params.len(),
                            args.len()
                        ),
                    );
                } else {
                    for (i, (expected, got)) in params.iter().zip(arg_types.iter()).enumerate() {
                        if !fits(expected, got) {
                            self.error(
                                args[i].span,
                                format!(
                                    "argument {} of `{name}` must be `{expected}`, found `{got}`",
                                    i + 1
                                ),
                            );
                        }
                    }
                }
                self.calls.insert(expr.id, CallKind::Value);
                return *ret;
            }
        }
        // Check the receiver/list first: methods are dispatched on its type and
        // higher-order builtins need its element type.
        //
        // `Order.Paid(2)` / `Order::Paid(2)` is parsed as a method-style call
        // with the enum name as the receiver. Resolve it before checking the
        // receiver as a value.
        if let Some(ExprKind::Var(enum_name)) = args.first().map(|a| &a.kind) {
            if let Some(info) = self.enums.get(enum_name).cloned() {
                if let Some((_, payload)) =
                    info.variants.iter().find(|(v, _)| v == name).cloned()
                {
                    let payload_args = &args[1..];
                    if info.type_params.is_empty() && payload.len() == payload_args.len() {
                        for (i, arg) in payload_args.iter().enumerate() {
                            let got = self.check_expr(arg);
                            if !fits(&payload[i], &got) {
                                self.error(
                                    arg.span,
                                    format!(
                                        "`{enum_name}::{name}` value {} must be `{}`, found `{got}`",
                                        i + 1,
                                        payload[i]
                                    ),
                                );
                            }
                        }
                        self.calls.insert(
                            expr.id,
                            CallKind::EnumVariant(enum_name.clone(), name.to_string()),
                        );
                        return Type::Named(enum_name.clone());
                    }
                }
            }
        }
        // JSON constructor literals are allowed to mix value types: the
        // constructor converts each plain value to Json. This is the natural
        // shape an AI writes (`JSON表({"name": "xuan", "ok": true})`).
        if !self.fns.contains_key(name) {
            match crate::lang::canonical_builtin(name) {
                Some("json_object") if args.len() == 1 => {
                    if let ExprKind::MapLit(pairs) = &args[0].kind {
                        for (key, value) in pairs {
                            let key_ty = self.check_expr(key);
                            if key_ty != Type::Str {
                                self.error(key.span, "JSON object keys must be `string`");
                            }
                            self.check_expr(value);
                        }
                        self.calls
                            .insert(expr.id, CallKind::Builtin("json_object".to_string()));
                        return Type::Json;
                    }
                }
                Some("json_array") if args.len() == 1 => {
                    if let ExprKind::List(items) = &args[0].kind {
                        for item in items {
                            self.check_expr(item);
                        }
                        self.calls
                            .insert(expr.id, CallKind::Builtin("json_array".to_string()));
                        return Type::Json;
                    }
                }
                _ => {}
            }
        }
        let first_ty = if args.is_empty() {
            None
        } else if !self.fns.contains_key(name)
            && crate::lang::canonical_builtin(name) == Some("json_array")
            && is_empty_list(&args[0])
        {
            let ty = Type::List(Box::new(Type::Json));
            self.set_type(&args[0], ty.clone());
            Some(ty)
        } else if !self.fns.contains_key(name)
            && crate::lang::canonical_builtin(name) == Some("json_object")
            && is_empty_map(&args[0])
        {
            let ty = Type::Map(Box::new(Type::Str), Box::new(Type::Json));
            self.set_type(&args[0], ty.clone());
            Some(ty)
        } else {
            Some(self.check_expr(&args[0]))
        };
        // Methods win over functions and builtins when the receiver has one.
        let receiver_method = match &first_ty {
            Some(ty @ (Type::Named(_) | Type::Generic(_, _))) => self
                .method_signature(ty, name)
                .or_else(|| self.trait_method_for_type(type_name(ty), name)),
            Some(Type::Param(param)) => self.trait_method_for_bounds(param, name),
            _ => None,
        };
        if let Some(sig) = receiver_method {
            let owner_text = match &first_ty {
                Some(ty @ (Type::Named(_) | Type::Generic(_, _))) => {
                    type_name(ty).to_string()
                }
                Some(Type::Param(param)) => param.clone(),
                _ => String::new(),
            };
            let mut arg_types = Vec::new();
            for arg in args.iter().skip(1) {
                arg_types.push(self.check_expr(arg));
            }
            self.calls
                .insert(expr.id, CallKind::Method(name.to_string()));
            return self.check_method_call(expr, name, &owner_text, &sig, args, &arg_types);
        }
        // User functions shadow builtins, including Chinese aliases.
        if self.fns.contains_key(name) {
            let mut arg_types = Vec::new();
            if let Some(ty) = &first_ty {
                arg_types.push(ty.clone());
            }
            for arg in args.iter().skip(1) {
                arg_types.push(self.check_expr(arg));
            }
            let kind = if self.externs.contains(name) {
                CallKind::Extern(name.to_string())
            } else {
                CallKind::Function(name.to_string())
            };
            self.calls.insert(expr.id, kind);
            return self.check_user_call(expr, name, &arg_types, args);
        }
        // `Order.Paid(2)` / `Order::Paid(2)` parsed as a method-style call.
        if let Some(ExprKind::Var(enum_name)) = args.first().map(|a| &a.kind) {
            if let Some(info) = self.enums.get(enum_name).cloned() {
                if let Some((_, payload)) =
                    info.variants.iter().find(|(v, _)| v == name).cloned()
                {
                    let payload_args = &args[1..];
                    if info.type_params.is_empty() && payload.len() == payload_args.len() {
                        for (i, arg) in payload_args.iter().enumerate() {
                            let got = self.check_expr(arg);
                            if !fits(&payload[i], &got) {
                                self.error(
                                    arg.span,
                                    format!(
                                        "`{enum_name}::{name}` value {} must be `{}`, found `{got}`",
                                        i + 1,
                                        payload[i]
                                    ),
                                );
                            }
                        }
                        self.calls.insert(
                            expr.id,
                            CallKind::EnumVariant(enum_name.clone(), name.to_string()),
                        );
                        return Type::Named(enum_name.clone());
                    }
                }
            }
        }
        if let Some((enum_name, payload, type_params)) = self.find_variant(name) {
            if type_params == 0 && payload.len() == args.len() {
                for (i, arg) in args.iter().enumerate() {
                    let got = self.check_expr(arg);
                    if let Some(expected) = payload.get(i) {
                        if !fits(expected, &got) {
                            self.error(
                                arg.span,
                                format!(
                                    "`{enum_name}::{name}` value {} must be `{expected}`, found `{got}`",
                                    i + 1
                                ),
                            );
                        }
                    }
                }
                self.calls.insert(
                    expr.id,
                    CallKind::EnumVariant(enum_name.clone(), name.to_string()),
                );
                return Type::Named(enum_name);
            }
        }
        let Some(canonical) = crate::lang::canonical_builtin(name) else {
            match &first_ty {
                Some(Type::Named(owner)) => self.error(
                    expr.span,
                    format!("`{name}` is not a function or a method on `{owner}`"),
                ),
                _ => self.error(expr.span, format!("unknown function `{name}`")),
            }
            return Type::Int;
        };
        self.calls
            .insert(expr.id, CallKind::Builtin(canonical.to_string()));
        // Closures get their parameter types from the list, so these builtins
        // check their arguments in a fixed order instead of up front.
        if matches!(canonical, "map" | "filter" | "reduce" | "sort_by" | "find") {
            return self.check_higher_order(expr, canonical, args, first_ty);
        }
        let mut arg_types = Vec::new();
        if let Some(ty) = &first_ty {
            arg_types.push(ty.clone());
        }
        for arg in args.iter().skip(1) {
            arg_types.push(self.check_expr(arg));
        }
        match canonical {
            "len" => {
                if arg_types.len() != 1 {
                    self.error(expr.span, "`len` takes exactly one argument");
                } else if !matches!(
                    arg_types[0],
                    Type::Str | Type::List(_) | Type::Map(_, _)
                ) {
                    self.error(
                        args[0].span,
                        format!(
                            "`len` needs a `string`, list or map, found `{}`",
                            arg_types[0]
                        ),
                    );
                }
                Type::Int
            }
            "to_string" => {
                if arg_types.len() != 1 {
                    self.error(expr.span, "`to_string` takes exactly one argument");
                } else if !arg_types[0].is_scalar() {
                    self.error(
                        args[0].span,
                        format!("`to_string` cannot convert `{}`", arg_types[0]),
                    );
                }
                Type::Str
            }
            "char_at" => {
                let mut ty = Type::Int;
                if arg_types.len() == 1 {
                    // `字(s)` is the character count, `字(s,i)` one character.
                    if !matches!(arg_types[0], Type::Str | Type::List(_)) {
                        self.error(
                            args[0].span,
                            format!("`字` needs a `string` or list, found `{}`", arg_types[0]),
                        );
                    }
                } else if arg_types.len() != 2 {
                    self.error(expr.span, "`char_at` takes one or two arguments");
                } else {
                    if arg_types[1] != Type::Int {
                        self.error(
                            args[1].span,
                            format!("`char_at` index must be `int`, found `{}`", arg_types[1]),
                        );
                    }
                    ty = match &arg_types[0] {
                        Type::Str => Type::Str,
                        Type::List(inner) => (**inner).clone(),
                        other => {
                            self.error(
                                args[0].span,
                                format!("`char_at` needs a `string` or a list, found `{other}`"),
                            );
                            Type::Str
                        }
                    };
                }
                ty
            }
            "range" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Int {
                    self.error(args[0].span, "`range` needs an `int`");
                }
                Type::List(Box::new(Type::Int))
            }
            "push" => {
                if arg_types.len() != 2 {
                    self.error(expr.span, "`push` takes exactly two arguments");
                } else {
                    let ok_list = match &arg_types[0] {
                        Type::List(inner) => **inner == arg_types[1],
                        _ => false,
                    };
                    if !ok_list {
                        self.error(
                            args[0].span,
                            format!(
                                "`push` needs a list whose element type matches `{}`, found `{}`",
                                arg_types[1], arg_types[0]
                            ),
                        );
                    }
                    match &args[0].kind {
                        ExprKind::Var(var) => {
                            if self.lookup(var).is_none() {
                                self.error(args[0].span, format!("unknown variable `{var}`"));
                            }
                        }
                        _ => self.error(
                            args[0].span,
                            "`push` needs a list variable as its first argument",
                        ),
                    }
                }
                // Returning the list lets `xs = push(xs, v)` work; statement
                // uses simply discard the value.
                match arg_types.first() {
                    Some(ty @ Type::List(_)) => ty.clone(),
                    _ => Type::Unit,
                }
            }
            "split" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Str || arg_types[1] != Type::Str)
                {
                    self.error(
                        args[0].span,
                        "`split` needs a `string` and a `string` separator",
                    );
                }
                Type::List(Box::new(Type::Str))
            }
            "join" => {
                self.expect_args(expr, name, &arg_types, 2);
                let list_join = arg_types.len() == 2
                    && arg_types[0] == Type::List(Box::new(Type::Str))
                    && arg_types[1] == Type::Str;
                // `合(a, b)` on two strings is the natural "combine" spelling.
                let string_join = arg_types.len() == 2
                    && arg_types[0] == Type::Str
                    && arg_types[1] == Type::Str;
                if !list_join && !string_join && arg_types.len() == 2 {
                    self.error(
                        args[0].span,
                        "`join` needs `[string]` and a separator, or two strings",
                    );
                }
                Type::Str
            }
            "trim" => {
                if arg_types.len() != 1 && arg_types.len() != 2 {
                    self.error(expr.span, "`trim` takes a string and optional characters");
                }
                if !arg_types.is_empty() && arg_types[0] != Type::Str {
                    self.error(args[0].span, "`trim` needs a `string`");
                }
                if arg_types.len() == 2 && arg_types[1] != Type::Str {
                    self.error(args[1].span, "`trim` characters must be a `string`");
                }
                Type::Str
            }
            "upper" | "lower" | "str_reverse" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(
                        args[0].span,
                        format!("`{name}` needs a `string`, found `{}`", arg_types[0]),
                    );
                }
                Type::Str
            }
            "contains" | "starts_with" | "ends_with" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Str || arg_types[1] != Type::Str)
                {
                    self.error(args[0].span, format!("`{name}` needs two `string` values"));
                }
                Type::Bool
            }
            "to_int" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1
                    && arg_types[0] != Type::Str
                    && arg_types[0] != Type::Float
                {
                    self.error(
                        args[0].span,
                        format!(
                            "`to_int` needs a `string` or `float`, found `{}`",
                            arg_types[0]
                        ),
                    );
                }
                Type::Int
            }
            "to_float" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1
                    && arg_types[0] != Type::Int
                    && arg_types[0] != Type::Str
                    && arg_types[0] != Type::Float
                {
                    self.error(
                        args[0].span,
                        format!(
                            "`to_float` needs an `int`, `float` or `string`, found `{}`",
                            arg_types[0]
                        ),
                    );
                }
                Type::Float
            }
            "replace" => {
                self.expect_args(expr, name, &arg_types, 3);
                if arg_types.len() == 3 && arg_types.iter().any(|t| *t != Type::Str) {
                    self.error(args[0].span, "`replace` needs three `string` values");
                }
                Type::Str
            }
            "abs" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1
                    && arg_types[0] != Type::Int
                    && arg_types[0] != Type::Float
                {
                    self.error(args[0].span, "`abs` needs an `int` or `float`");
                }
                arg_types.first().cloned().unwrap_or(Type::Int)
            }
            "min" | "max" => {
                if arg_types.len() == 1 {
                    match &arg_types[0] {
                        Type::List(inner)
                            if matches!(**inner, Type::Int | Type::Float | Type::Str) =>
                        {
                            return (**inner).clone();
                        }
                        Type::Str => return Type::Str,
                        other => self.error(
                            args[0].span,
                            format!(
                                "`{name}` needs two values or a list of `int`/`float`/`string`, found `{other}`"
                            ),
                        ),
                    }
                    return Type::Int;
                }
                self.expect_args(expr, name, &arg_types, 2);
                let ints = arg_types.len() == 2
                    && arg_types[0] == Type::Int
                    && arg_types[1] == Type::Int;
                let floats = arg_types.len() == 2
                    && arg_types[0] == Type::Float
                    && arg_types[1] == Type::Float;
                if !ints && !floats && arg_types.len() == 2 {
                    self.error(
                        args[0].span,
                        format!("`{name}` needs two `int` or two `float` values"),
                    );
                }
                if floats {
                    Type::Float
                } else {
                    Type::Int
                }
            }
            "get" => {
                if arg_types.len() != 2 && arg_types.len() != 3 {
                    self.error(
                        expr.span,
                        "`get` takes a map, a key and an optional default",
                    );
                    return Type::Int;
                }
                let (key, value) = self.map_parts(&arg_types[0], args[0].span, "get");
                if !fits(&key, &arg_types[1]) {
                    self.error(
                        args[1].span,
                        format!("`get` key must be `{key}`, found `{}`", arg_types[1]),
                    );
                }
                if arg_types.len() == 3 {
                    if !fits(&value, &arg_types[2]) {
                        self.error(
                            args[2].span,
                            format!(
                                "`get` default must be `{value}`, found `{}`",
                                arg_types[2]
                            ),
                        );
                    }
                    value
                } else {
                    Type::Result(Box::new(value))
                }
            }
            "has" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2 {
                    let (key, _) = self.map_parts(&arg_types[0], args[0].span, "has");
                    if !fits(&key, &arg_types[1]) {
                        self.error(
                            args[1].span,
                            format!("`has` key must be `{key}`, found `{}`", arg_types[1]),
                        );
                    }
                }
                Type::Bool
            }
            "set" | "delete" => {
                let wanted = if canonical == "set" { 3 } else { 2 };
                self.expect_args(expr, name, &arg_types, wanted);
                if arg_types.len() == wanted {
                    let (key, value) = self.map_parts(&arg_types[0], args[0].span, name);
                    if !fits(&key, &arg_types[1]) {
                        self.error(
                            args[1].span,
                            format!("`{name}` key must be `{key}`, found `{}`", arg_types[1]),
                        );
                    }
                    if wanted == 3 && !fits(&value, &arg_types[2]) {
                        self.error(
                            args[2].span,
                            format!(
                                "`{name}` value must be `{value}`, found `{}`",
                                arg_types[2]
                            ),
                        );
                    }
                    match &args[0].kind {
                        ExprKind::Var(var) => {
                            if self.lookup(var).is_none() {
                                self.error(args[0].span, format!("unknown variable `{var}`"));
                            }
                        }
                        ExprKind::Field(_, _) => {
                            if let Some(root) = root_var(&args[0]) {
                                if self.lookup(root).is_none() {
                                    self.error(
                                        args[0].span,
                                        format!("unknown variable `{root}`"),
                                    );
                                }
                            }
                        }
                        _ => self.error(
                            args[0].span,
                            format!("`{name}` needs a map variable or field as its first argument"),
                        ),
                    }
                }
                Type::Unit
            }
            "keys" | "values" => {
                self.expect_args(expr, name, &arg_types, 1);
                let (key, value) = if arg_types.len() == 1 {
                    self.map_parts(&arg_types[0], args[0].span, name)
                } else {
                    (Type::Str, Type::Int)
                };
                Type::List(Box::new(if canonical == "keys" { key } else { value }))
            }
            "ok" => {
                self.expect_args(expr, name, &arg_types, 1);
                let ty = arg_types.first().cloned().unwrap_or(Type::Int);
                if ty.is_unit() {
                    self.error(args[0].span, "`ok` cannot wrap a unit value");
                }
                Type::Result(Box::new(ty))
            }
            "err" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(
                        args[0].span,
                        format!("`err` needs a `string` message, found `{}`", arg_types[0]),
                    );
                }
                Type::Result(Box::new(Type::Unit))
            }
            "is_ok" | "is_err" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 {
                    self.result_inner(&arg_types[0], args[0].span, name);
                }
                Type::Bool
            }
            "unwrap" => {
                self.expect_args(expr, name, &arg_types, 1);
                let ty = if arg_types.len() == 1 {
                    self.result_inner(&arg_types[0], args[0].span, name)
                } else {
                    Type::Int
                };
                if ty.is_unit() {
                    self.error(expr.span, "`unwrap` needs a `Result` that carries a value");
                }
                ty
            }
            "unwrap_or" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2 {
                    let mut ty = self.result_inner(&arg_types[0], args[0].span, name);
                    if ty.is_unit() {
                        // `err(...)` is `Result[unit]`; the default supplies
                        // the payload type.
                        ty = arg_types[1].clone();
                    } else if !fits(&ty, &arg_types[1]) {
                        self.error(
                            args[1].span,
                            format!(
                                "`unwrap_or` default must be `{ty}`, found `{}`",
                                arg_types[1]
                            ),
                        );
                    }
                    ty
                } else {
                    Type::Int
                }
            }
            "error" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 {
                    self.result_inner(&arg_types[0], args[0].span, name);
                }
                Type::Str
            }
            "args" => {
                self.expect_args(expr, name, &arg_types, 0);
                Type::List(Box::new(Type::Str))
            }
            "read_file" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(
                        args[0].span,
                        format!("`read_file` needs a `string` path, found `{}`", arg_types[0]),
                    );
                }
                Type::Result(Box::new(Type::Str))
            }
            "write_file" | "append_file" => {
                self.expect_args(expr, name, &arg_types, 2);
                for (i, arg) in args.iter().enumerate() {
                    if arg_types.get(i).is_some_and(|t| *t != Type::Str) {
                        self.error(
                            arg.span,
                            format!(
                                "`{name}` argument {} must be a `string`, found `{}`",
                                i + 1,
                                arg_types[i]
                            ),
                        );
                    }
                }
                Type::Result(Box::new(Type::Unit))
            }
            "file_exists" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(
                        args[0].span,
                        format!(
                            "`file_exists` needs a `string` path, found `{}`",
                            arg_types[0]
                        ),
                    );
                }
                Type::Bool
            }
            "read_line" | "read_all" => {
                self.expect_args(expr, name, &arg_types, 0);
                Type::Result(Box::new(Type::Str))
            }
            "env" => {
                if arg_types.len() != 1 && arg_types.len() != 2 {
                    self.error(expr.span, "`env` takes a name and an optional default");
                    return Type::Str;
                }
                if arg_types[0] != Type::Str {
                    self.error(args[0].span, "`env` needs a `string` name");
                }
                if arg_types.len() == 2 {
                    if arg_types[1] != Type::Str {
                        self.error(
                            args[1].span,
                            "`env` default must be a `string`",
                        );
                    }
                    Type::Str
                } else {
                    Type::Result(Box::new(Type::Str))
                }
            }
            "exit" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Int {
                    self.error(args[0].span, "`exit` needs an `int` status");
                }
                Type::Unit
            }
            "eprint" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0].is_unit() {
                    self.error(args[0].span, "cannot print a unit value");
                }
                Type::Unit
            }
            "assert" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Bool {
                    self.error(
                        args[0].span,
                        format!("`assert` needs a `bool`, found `{}`", arg_types[0]),
                    );
                }
                Type::Unit
            }
            "assert_eq" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2 {
                    if arg_types[0] != arg_types[1] {
                        self.error(
                            expr.span,
                            format!(
                                "`assert_eq` needs two values of one type, found `{}` and `{}`",
                                arg_types[0], arg_types[1]
                            ),
                        );
                    } else if arg_types[0].is_unit() {
                        self.error(args[0].span, "`assert_eq` cannot compare unit values");
                    } else if matches!(arg_types[0], Type::Fn(_, _)) {
                        self.error(args[0].span, "`assert_eq` cannot compare functions");
                    }
                }
                Type::Unit
            }
            "sort" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 {
                    match &arg_types[0] {
                        Type::List(inner)
                            if matches!(**inner, Type::Int | Type::Float | Type::Str) => {}
                        Type::List(inner) => self.error(
                            args[0].span,
                            format!(
                                "`sort` needs a list of `int`, `float` or `string`, found `[{inner}]`"
                            ),
                        ),
                        other => self.error(
                            args[0].span,
                            format!("`sort` needs a list, found `{other}`"),
                        ),
                    }
                }
                arg_types.first().cloned().unwrap_or(Type::Int)
            }
            "index_of" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2 {
                    match &arg_types[0] {
                        Type::List(inner) => {
                            if !fits(inner, &arg_types[1]) {
                                self.error(
                                    args[1].span,
                                    format!(
                                        "`index_of` value must be `{inner}`, found `{}`",
                                        arg_types[1]
                                    ),
                                );
                            }
                        }
                        other => self.error(
                            args[0].span,
                            format!("`index_of` needs a list, found `{other}`"),
                        ),
                    }
                }
                Type::Int
            }
            "words" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(args[0].span, "`words` needs a `string`");
                }
                Type::List(Box::new(Type::Str))
            }
            "slice" => {
                if arg_types.len() != 2 && arg_types.len() != 3 {
                    self.error(expr.span, "`slice` takes (string, start) or (string, start, end)");
                } else if arg_types[0] != Type::Str
                    || arg_types[1] != Type::Int
                    || (arg_types.len() == 3 && arg_types[2] != Type::Int)
                {
                    self.error(
                        args[0].span,
                        "`slice` needs a `string`, a start and an optional end",
                    );
                }
                Type::Str
            }
            "concat" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2 {
                    if arg_types[0] == Type::Str && arg_types[1] == Type::Str {
                        return Type::Str;
                    }
                    if let (Type::List(a), Type::List(b)) = (&arg_types[0], &arg_types[1]) {
                        if fits(a, b) || fits(b, a) {
                            return Type::List(a.clone());
                        }
                    }
                    self.error(args[0].span, "`concat` needs two `string` values or two lists");
                }
                Type::Str
            }
            "lines" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(args[0].span, "`lines` needs a `string`");
                }
                Type::List(Box::new(Type::Str))
            }
            "repeat" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Str || arg_types[1] != Type::Int)
                {
                    self.error(args[0].span, "`repeat` needs a `string` and an `int`");
                }
                Type::Str
            }
            "sum" => {
                self.expect_args(expr, name, &arg_types, 1);
                let mut out = Type::Int;
                if arg_types.len() == 1 {
                    match &arg_types[0] {
                        Type::List(inner) if **inner == Type::Float => out = Type::Float,
                        Type::List(inner) if **inner == Type::Int => out = Type::Int,
                        other => self.error(
                            args[0].span,
                            format!("`sum` needs a list of `int` or `float`, found `{other}`"),
                        ),
                    }
                }
                out
            }
            "reverse" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 {
                    match &arg_types[0] {
                        Type::List(_) => {}
                        other => self.error(
                            args[0].span,
                            format!("`reverse` needs a list, found `{other}`"),
                        ),
                    }
                }
                arg_types.first().cloned().unwrap_or(Type::Int)
            }
            "json_parse" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(args[0].span, "`json_parse` needs a `string`");
                }
                Type::Result(Box::new(Type::Json))
            }
            "json_stringify" | "json_pretty" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Json {
                    self.error(
                        args[0].span,
                        format!("`{name}` needs a `Json` value, found `{}`", arg_types[0]),
                    );
                }
                Type::Str
            }
            "json_type" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Json {
                    self.error(args[0].span, "`json_type` needs a `Json` value");
                }
                Type::Str
            }
            "json_get" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Json || arg_types[1] != Type::Str)
                {
                    self.error(
                        args[0].span,
                        "`json_get` needs a `Json` object and a `string` key",
                    );
                }
                Type::Json
            }
            "json_at" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Json || arg_types[1] != Type::Int)
                {
                    self.error(
                        args[0].span,
                        "`json_at` needs a `Json` array and an `int` index",
                    );
                }
                Type::Json
            }
            "json_len" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Json {
                    self.error(args[0].span, "`json_len` needs a `Json` value");
                }
                Type::Int
            }
            "json_has" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Json || arg_types[1] != Type::Str)
                {
                    self.error(
                        args[0].span,
                        "`json_has` needs a `Json` object and a `string` key",
                    );
                }
                Type::Bool
            }
            "json_keys" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Json {
                    self.error(args[0].span, "`json_keys` needs a `Json` value");
                }
                Type::List(Box::new(Type::Str))
            }
            "json_path" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Json || arg_types[1] != Type::Str)
                {
                    self.error(
                        args[0].span,
                        "`json_path` needs a `Json` value and a `string` path",
                    );
                }
                Type::Json
            }
            "json_path_has" => {
                self.expect_args(expr, name, &arg_types, 2);
                if arg_types.len() == 2
                    && (arg_types[0] != Type::Json || arg_types[1] != Type::Str)
                {
                    self.error(
                        args[0].span,
                        "`json_path_has` needs a `Json` value and a `string` path",
                    );
                }
                Type::Bool
            }
            "json_path_set" => {
                self.expect_args(expr, name, &arg_types, 3);
                if arg_types.len() == 3
                    && (arg_types[0] != Type::Json
                        || arg_types[1] != Type::Str
                        || arg_types[2] != Type::Json)
                {
                    self.error(
                        args[0].span,
                        "`json_path_set` needs a `Json` value, a `string` path and a `Json` value",
                    );
                }
                Type::Json
            }
            "json_as_int" => {
                self.check_json_scalar_args(expr, name, &arg_types, args);
                Type::Int
            }
            "json_as_float" => {
                self.check_json_scalar_args(expr, name, &arg_types, args);
                Type::Float
            }
            "json_as_str" => {
                self.check_json_scalar_args(expr, name, &arg_types, args);
                Type::Str
            }
            "json_as_bool" => {
                self.check_json_scalar_args(expr, name, &arg_types, args);
                Type::Bool
            }
            "json_null" => {
                self.expect_args(expr, name, &arg_types, 0);
                Type::Json
            }
            "json_bool" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Bool {
                    self.error(args[0].span, "`json_bool` needs a `bool`");
                }
                Type::Json
            }
            "json_int" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Int {
                    self.error(args[0].span, "`json_int` needs an `int`");
                }
                Type::Json
            }
            "json_float" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Float {
                    self.error(args[0].span, "`json_float` needs a `float`");
                }
                Type::Json
            }
            "json_str" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Str {
                    self.error(args[0].span, "`json_str` needs a `string`");
                }
                Type::Json
            }
            "json_array" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1
                    && arg_types[0] != Type::List(Box::new(Type::Json))
                {
                    self.error(args[0].span, "`json_array` needs a list of `Json` values");
                }
                Type::Json
            }
            "json_object" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1
                    && arg_types[0] != Type::Map(Box::new(Type::Str), Box::new(Type::Json))
                {
                    self.error(
                        args[0].span,
                        "`json_object` needs a `{string: Json}` map",
                    );
                }
                Type::Json
            }
            "now" | "now_ms" => {
                self.expect_args(expr, name, &arg_types, 0);
                Type::Int
            }
            "sleep" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Int {
                    self.error(args[0].span, "`sleep` needs an `int` number of milliseconds");
                }
                Type::Unit
            }
            "iso_time" | "iso_date" | "clock_time" => {
                if !matches!(arg_types.len(), 1 | 2) {
                    self.error(
                        expr.span,
                        format!("`{name}` takes one or two arguments, found {}", arg_types.len()),
                    );
                }
                for (index, ty) in arg_types.iter().enumerate().take(2) {
                    if *ty != Type::Int {
                        let what = if index == 0 {
                            "Unix timestamp"
                        } else {
                            "offset in minutes"
                        };
                        self.error(
                            args[index].span,
                            format!("`{name}` needs an `int` {what}, found `{ty}`"),
                        );
                    }
                }
                Type::Str
            }
            "timezone_offset" => {
                self.expect_args(expr, name, &arg_types, 0);
                Type::Int
            }
            "local_time" | "local_date" | "local_clock" => {
                self.expect_args(expr, name, &arg_types, 1);
                if arg_types.len() == 1 && arg_types[0] != Type::Int {
                    self.error(
                        args[0].span,
                        format!("`{name}` needs an `int` Unix timestamp"),
                    );
                }
                Type::Str
            }
            "unix_time" => {
                self.expect_args(expr, name, &arg_types, 7);
                for (index, ty) in arg_types.iter().enumerate().take(7) {
                    if *ty != Type::Int {
                        self.error(
                            args[index].span,
                            format!(
                                "argument {} of `unix_time` must be `int`, found `{ty}`",
                                index + 1
                            ),
                        );
                    }
                }
                Type::Int
            }
            _ => {
                self.error(expr.span, format!("unknown function `{name}`"));
                Type::Int
            }
        }
    }

    fn method_sig(&self, owner: &str, name: &str) -> Option<&FnSig> {
        self.structs
            .get(owner)
            .and_then(|info| info.methods.get(name))
            .or_else(|| self.enums.get(owner).and_then(|info| info.methods.get(name)))
    }

    fn check_method_call(
        &mut self,
        expr: &Expr,
        name: &str,
        owner: &str,
        sig: &FnSig,
        args: &[Expr],
        arg_types: &[Type],
    ) -> Type {
        if sig.params.len() != arg_types.len() {
            self.error(
                expr.span,
                format!(
                    "method `{name}` on `{owner}` takes {} argument(s), found {}",
                    sig.params.len(),
                    arg_types.len()
                ),
            );
        } else {
            for (i, (expected, got)) in sig.params.iter().zip(arg_types.iter()).enumerate() {
                if !fits(expected, got) {
                    self.error(
                        args[i + 1].span,
                        format!(
                            "argument {} of `{name}` must be `{expected}`, found `{got}`",
                            i + 1
                        ),
                    );
                }
            }
        }
        sig.ret.clone()
    }

    fn check_user_call(
        &mut self,
        expr: &Expr,
        name: &str,
        arg_types: &[Type],
        args: &[Expr],
    ) -> Type {
        let Some(sig) = self.fns.get(name).cloned() else {
            self.error(expr.span, format!("unknown function `{name}`"));
            return Type::Int;
        };
        if !sig.type_params.is_empty() {
            if sig.params.len() != args.len() {
                self.error(
                    expr.span,
                    format!(
                        "`{name}` takes {} argument(s), found {}",
                        sig.params.len(),
                        args.len()
                    ),
                );
                return Type::Int;
            }
            let mut subst = HashMap::new();
            for (i, (expected, got)) in sig.params.iter().zip(arg_types.iter()).enumerate() {
                if !unify(expected, got, &mut subst) {
                    self.error(
                        args[i].span,
                        format!(
                            "argument {} of `{name}` does not match `{expected}`",
                            i + 1
                        ),
                    );
                }
            }
            for tp in &sig.type_params {
                match subst.get(&tp.name) {
                    Some(concrete) => {
                        if concrete.contains_fn() {
                            self.error(
                                expr.span,
                                format!(
                                    "function types cannot instantiate `{}` yet",
                                    tp.name
                                ),
                            );
                            continue;
                        }
                        for bound in &tp.bounds {
                            if !self.satisfies(concrete, bound) {
                                self.error(
                                    expr.span,
                                    format!(
                                        "`{}` must implement `{bound}` to satisfy `{name}`, but `{concrete}` does not",
                                        tp.name
                                    ),
                                );
                            }
                        }
                    }
                    None => self.error(
                        expr.span,
                        format!("cannot infer type parameter `{}` for `{name}`", tp.name),
                    ),
                }
            }
            return apply_subst(&sig.ret, &subst);
        }
        if sig.params.len() != args.len() {
            self.error(
                expr.span,
                format!(
                    "`{name}` takes {} argument(s), found {}",
                    sig.params.len(),
                    args.len()
                ),
            );
        } else {
            for (i, (expected, got)) in sig.params.iter().zip(arg_types.iter()).enumerate() {
                if !fits(expected, got) {
                    self.error(
                        args[i].span,
                        format!(
                            "argument {} of `{name}` must be `{expected}`, found `{got}`",
                            i + 1
                        ),
                    );
                }
            }
        }
        sig.ret
    }

    fn satisfies(&self, ty: &Type, bound: &str) -> bool {
        match ty {
            Type::Named(name) | Type::Generic(name, _) => self
                .impls
                .iter()
                .any(|(trait_name, type_name)| trait_name == bound && type_name == name),
            Type::Param(name) => self
                .type_bounds
                .get(name)
                .map(|bounds| bounds.iter().any(|b| b == bound))
                .unwrap_or(false),
            _ => false,
        }
    }

    fn method_signature(&self, ty: &Type, name: &str) -> Option<FnSig> {
        match ty {
            Type::Named(owner) => self.method_sig(owner, name).cloned(),
            Type::Generic(owner, args) => {
                let params = self
                    .structs
                    .get(owner)
                    .map(|info| info.type_params.clone())
                    .or_else(|| self.enums.get(owner).map(|info| info.type_params.clone()))
                    .unwrap_or_default();
                let subst: HashMap<String, Type> = params
                    .iter()
                    .cloned()
                    .zip(args.iter().cloned())
                    .collect();
                self.method_sig(owner, name).map(|sig| FnSig {
                    params: sig
                        .params
                        .iter()
                        .map(|ty| apply_subst(ty, &subst))
                        .collect(),
                    ret: apply_subst(&sig.ret, &subst),
                    type_params: sig.type_params.clone(),
                })
            }
            _ => None,
        }
    }

    fn trait_method_for_type(&self, owner: &str, name: &str) -> Option<FnSig> {
        for (trait_name, methods) in &self.traits {
            if self
                .impls
                .iter()
                .any(|(t, y)| t == trait_name && y == owner)
            {
                if let Some(sig) = methods.get(name) {
                    return Some(sig.clone());
                }
            }
        }
        None
    }

    fn trait_method_for_bounds(&self, param: &str, name: &str) -> Option<FnSig> {
        if let Some(bounds) = self.type_bounds.get(param) {
            for bound in bounds {
                if let Some(methods) = self.traits.get(bound) {
                    if let Some(sig) = methods.get(name) {
                        return Some(sig.clone());
                    }
                }
            }
        }
        None
    }

    fn check_higher_order(
        &mut self,
        expr: &Expr,
        name: &str,
        args: &[Expr],
        first_ty: Option<Type>,
    ) -> Type {
        let wanted = match name {
            "reduce" => 3,
            "sort_by" | "find" => 2,
            _ => 2,
        };
        if args.len() != wanted {
            self.error(expr.span, format!("`{name}` takes {wanted} arguments"));
            return Type::Int;
        }
        let list_ty = first_ty.unwrap_or(Type::Int);
        let elem = match &list_ty {
            Type::List(inner) => (**inner).clone(),
            other => {
                self.error(
                    args[0].span,
                    format!("`{name}` needs a list, found `{other}`"),
                );
                Type::Int
            }
        };
        match name {
            "sort_by" => {
                let out = self.check_callable(&args[1], &[elem.clone(), elem.clone()]);
                if out != Type::Bool {
                    self.error(
                        args[1].span,
                        format!("`sort_by` predicate must return `bool`, found `{out}`"),
                    );
                }
                Type::List(Box::new(elem))
            }
            "find" => {
                let out = self.check_callable(&args[1], &[elem]);
                if out != Type::Bool {
                    self.error(
                        args[1].span,
                        format!("`find` predicate must return `bool`, found `{out}`"),
                    );
                }
                Type::Int
            }
            "map" => {
                let out = self.check_callable(&args[1], &[elem]);
                Type::List(Box::new(out))
            }
            "filter" => {
                let out = self.check_callable(&args[1], &[elem.clone()]);
                if out != Type::Bool {
                    self.error(
                        args[1].span,
                        format!("`filter` closure must return `bool`, found `{out}`"),
                    );
                }
                Type::List(Box::new(elem))
            }
            "reduce" => {
                let init = self.check_expr(&args[1]);
                let out = self.check_callable(&args[2], &[init.clone(), elem]);
                if !fits(&init, &out) {
                    self.error(
                        args[2].span,
                        format!("`reduce` closure must return `{init}`, found `{out}`"),
                    );
                }
                init
            }
            _ => Type::Int,
        }
    }

    fn check_callable(&mut self, arg: &Expr, expected: &[Type]) -> Type {
        if matches!(arg.kind, ExprKind::Closure { .. }) {
            return self.check_closure(arg, expected);
        }
        let ty = self.check_expr(arg);
        match ty {
            Type::Fn(params, ret) => {
                let ok = params.len() == expected.len()
                    && params
                        .iter()
                        .zip(expected.iter())
                        .all(|(a, b)| fits(a, b) && fits(b, a));
                if !ok {
                    self.error(
                        arg.span,
                        "function value does not match the required parameters",
                    );
                }
                *ret
            }
            other => {
                self.error(
                    arg.span,
                    format!("expected a closure or function value, found `{other}`"),
                );
                Type::Int
            }
        }
    }

    fn check_closure(&mut self, expr: &Expr, expected: &[Type]) -> Type {
        let ExprKind::Closure {
            params,
            ret,
            body,
        } = &expr.kind
        else {
            self.error(expr.span, "expected a closure here, like `fn(x) { ... }`");
            let _ = self.check_expr(expr);
            return Type::Int;
        };
        if params.len() != expected.len() {
            self.error(
                expr.span,
                format!(
                    "closure takes {} argument(s), but {} were expected",
                    params.len(),
                    expected.len()
                ),
            );
        }
        self.scopes.push(HashMap::new());
        let mut param_types = Vec::new();
        for (i, (name, annotation)) in params.iter().enumerate() {
            let wanted = expected.get(i).cloned().unwrap_or(Type::Int);
            let ty = match annotation {
                Some(annotation) => {
                    let resolved = self
                        .resolve_type(annotation, expr.span)
                        .unwrap_or_else(|| wanted.clone());
                    if resolved != wanted {
                        self.error(
                            expr.span,
                            format!(
                                "closure parameter `{name}` must be `{wanted}`, found `{resolved}`"
                            ),
                        );
                    }
                    resolved
                }
                None => wanted,
            };
            param_types.push(ty.clone());
            self.scopes
                .last_mut()
                .unwrap()
                .insert(name.clone(), Var { ty });
        }
        let saved_loop = self.loop_depth;
        let saved_closure = self.in_closure;
        let saved_closure_ret = self.closure_ret.take();
        self.loop_depth = 0;
        self.in_closure = true;
        self.closure_ret = ret
            .as_ref()
            .and_then(|annotation| self.resolve_type(annotation, expr.span));
        self.check_stmts(body);
        let inferred_return = self.closure_ret.take();
        self.loop_depth = saved_loop;
        self.in_closure = saved_closure;
        self.closure_ret = saved_closure_ret;
        let body_ty = match body.last() {
            Some(Stmt {
                kind: StmtKind::ExprStmt(e),
                ..
            }) => self.expr_type(e),
            Some(Stmt {
                kind: StmtKind::Return(Some(e)),
                ..
            }) => self.expr_type(e),
            _ => inferred_return.unwrap_or(Type::Unit),
        };
        let ty = match ret {
            Some(annotation) => {
                let resolved = self
                    .resolve_type(annotation, expr.span)
                    .unwrap_or_else(|| body_ty.clone());
                if !fits(&resolved, &body_ty) {
                    self.error(
                        expr.span,
                        format!("closure returns `{body_ty}`, declared `{resolved}`"),
                    );
                }
                resolved
            }
            None => body_ty,
        };
        self.scopes.pop();
        self.closure_types
            .insert(expr.id, (param_types, ty.clone()));
        ty
    }
}

/// Match a generic parameter pattern against a concrete argument type.
fn unify(expected: &Type, actual: &Type, subst: &mut HashMap<String, Type>) -> bool {
    match (expected, actual) {
        (Type::Param(name), actual) => match subst.get(name) {
            Some(bound) => bound == actual || (fits(bound, actual) && fits(actual, bound)),
            None => {
                subst.insert(name.clone(), actual.clone());
                true
            }
        },
        (Type::List(a), Type::List(b)) => unify(a, b, subst),
        (Type::Map(ak, av), Type::Map(bk, bv)) => unify(ak, bk, subst) && unify(av, bv, subst),
        (Type::Result(a), Type::Result(b)) => unify(a, b, subst),
        (Type::Generic(an, aa), Type::Generic(bn, ba)) if an == bn && aa.len() == ba.len() => {
            aa.iter().zip(ba.iter()).all(|(a, b)| unify(a, b, subst))
        }
        (Type::Fn(ap, ar), Type::Fn(bp, br)) => {
            ap.len() == bp.len()
                && ap.iter().zip(bp.iter()).all(|(a, b)| unify(a, b, subst))
                && unify(ar, br, subst)
        }
        _ => fits(expected, actual) || fits(actual, expected),
    }
}

fn type_name(ty: &Type) -> &str {
    match ty {
        Type::Named(name) | Type::Generic(name, _) => name,
        _ => "",
    }
}

fn apply_subst(ty: &Type, subst: &HashMap<String, Type>) -> Type {    match ty {
        Type::Param(name) => subst.get(name).cloned().unwrap_or_else(|| ty.clone()),
        Type::List(inner) => Type::List(Box::new(apply_subst(inner, subst))),
        Type::Map(key, value) => Type::Map(
            Box::new(apply_subst(key, subst)),
            Box::new(apply_subst(value, subst)),
        ),
        Type::Result(inner) => Type::Result(Box::new(apply_subst(inner, subst))),
        Type::Generic(name, args) => Type::Generic(
            name.clone(),
            args.iter().map(|arg| apply_subst(arg, subst)).collect(),
        ),
        Type::Fn(params, ret) => Type::Fn(
            params.iter().map(|p| apply_subst(p, subst)).collect(),
            Box::new(apply_subst(ret, subst)),
        ),
        other => other.clone(),
    }
}

fn canonicalize_stmts(stmts: &mut [Stmt], fns: &HashSet<String>) {    for stmt in stmts {
        match &mut stmt.kind {
            StmtKind::Let { init, .. } => canonicalize_expr(init, fns),
            StmtKind::Set { target, value } => {
                canonicalize_expr(target, fns);
                canonicalize_expr(value, fns);
            }
            StmtKind::If {
                cond,
                then_body,
                else_body,
            } => {
                canonicalize_expr(cond, fns);
                canonicalize_stmts(then_body, fns);
                match else_body {
                    Some(ElseBranch::Else(body)) => canonicalize_stmts(body, fns),
                    Some(ElseBranch::ElseIf(inner)) => {
                        canonicalize_stmts(std::slice::from_mut(inner), fns)
                    }
                    None => {}
                }
            }
            StmtKind::While { cond, body } => {
                canonicalize_expr(cond, fns);
                canonicalize_stmts(body, fns);
            }
            StmtKind::For {
                start, end, body, ..
            } => {
                canonicalize_expr(start, fns);
                canonicalize_expr(end, fns);
                canonicalize_stmts(body, fns);
            }
            StmtKind::ForEach { iterable, body, .. } => {
                canonicalize_expr(iterable, fns);
                canonicalize_stmts(body, fns);
            }
            StmtKind::Match { scrutinee, arms } => {
                canonicalize_expr(scrutinee, fns);
                for arm in arms.iter_mut() {
                    canonicalize_stmts(&mut arm.body, fns);
                }
            }
            StmtKind::Return(Some(e)) | StmtKind::Print(e) | StmtKind::ExprStmt(e) => {
                canonicalize_expr(e, fns)
            }
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => {}
        }
    }
}

fn canonicalize_expr(e: &mut Expr, fns: &HashSet<String>) {
    match &mut e.kind {
        ExprKind::Call(name, args) => {
            for arg in args.iter_mut() {
                canonicalize_expr(arg, fns);
            }
            if !fns.contains(name.as_str()) {
                if let Some(canonical) = crate::lang::canonical_builtin(name) {
                    // If a user function shadows the canonical name, keep the
                    // alias the author wrote; it still selects the builtin.
                    if !fns.contains(canonical) {
                        *name = canonical.to_string();
                    }
                }
            }
        }
        ExprKind::List(items) => {
            for item in items.iter_mut() {
                canonicalize_expr(item, fns);
            }
        }
        ExprKind::MapLit(pairs) => {
            for (key, value) in pairs.iter_mut() {
                canonicalize_expr(key, fns);
                canonicalize_expr(value, fns);
            }
        }
        ExprKind::Index(list, index) => {
            canonicalize_expr(list, fns);
            canonicalize_expr(index, fns);
        }
        ExprKind::Slice {
            object, start, end, ..
        } => {
            canonicalize_expr(object, fns);
            canonicalize_expr(start, fns);
            canonicalize_expr(end, fns);
        }
        ExprKind::Field(object, _) => canonicalize_expr(object, fns),
        ExprKind::EnumLit { args, .. } => {
            for arg in args.iter_mut() {
                canonicalize_expr(arg, fns);
            }
        }
        ExprKind::Closure { body, .. } => canonicalize_stmts(body, fns),
        ExprKind::StructLit { fields, .. } => {
            for (_, value) in fields.iter_mut() {
                canonicalize_expr(value, fns);
            }
        }
        ExprKind::Unary(_, inner) | ExprKind::Propagate(inner) => {
            canonicalize_expr(inner, fns)
        }
        ExprKind::Binary(_, l, r) => {
            canonicalize_expr(l, fns);
            canonicalize_expr(r, fns);
        }
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Str(_) | ExprKind::Var(_) => {}
    }
}
