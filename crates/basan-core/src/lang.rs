//! Language surface variants.
//!
//! The lexer accepts the union of every variant's spellings. A variant only
//! controls which spelling the formatter/prompt emits. This lets all variants
//! share one parser, checker, IR and backend: a key architectural requirement
//! for fair benchmarking.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keyword {
    Fn,
    Let,
    Mut,
    If,
    Else,
    While,
    For,
    In,
    Return,
    Break,
    Continue,
    True,
    False,
    Print,
    Struct,
    Enum,
    Trait,
    Impl,
    Import,
    Extern,
    Match,
    TypeInt,
    TypeBool,
    TypeString,
    TypeFloat,
}

pub struct Variant {
    pub id: &'static str,
    pub label: &'static str,
    /// Prefer the compact surface: one-keyword `设` for `let mut` and
    /// parenthesis-free `印 expr;`. The long forms remain accepted.
    pub compact: bool,
    pub keywords: &'static [(Keyword, &'static str)],
}

impl Variant {
    pub fn spell(&self, kw: Keyword) -> &'static str {
        self.keywords
            .iter()
            .find(|(k, _)| *k == kw)
            .map(|(_, s)| *s)
            .expect("variant is missing a keyword")
    }
}

pub const EN: Variant = Variant {
    id: "en",
    label: "English keywords",
    compact: false,
    keywords: &[
        (Keyword::Fn, "fn"),
        (Keyword::Let, "let"),
        (Keyword::Mut, "mut"),
        (Keyword::If, "if"),
        (Keyword::Else, "else"),
        (Keyword::While, "while"),
        (Keyword::For, "for"),
        (Keyword::In, "in"),
        (Keyword::Return, "return"),
        (Keyword::Break, "break"),
        (Keyword::Continue, "continue"),
        (Keyword::True, "true"),
        (Keyword::False, "false"),
        (Keyword::Print, "print"),
        (Keyword::Struct, "struct"),
        (Keyword::Enum, "enum"),
        (Keyword::Trait, "trait"),
        (Keyword::Impl, "impl"),
        (Keyword::Import, "import"),
        (Keyword::Extern, "extern"),
        (Keyword::Match, "match"),
        (Keyword::TypeInt, "int"),
        (Keyword::TypeBool, "bool"),
        (Keyword::TypeString, "string"),
        (Keyword::TypeFloat, "float"),
    ],
};

pub const ZH: Variant = Variant {
    id: "zh",
    label: "Chinese keywords",
    compact: true,
    keywords: &[
        (Keyword::Fn, "函"),
        (Keyword::Let, "令"),
        (Keyword::Mut, "变"),
        (Keyword::If, "若"),
        (Keyword::Else, "否则"),
        (Keyword::While, "当"),
        (Keyword::For, "逐"),
        (Keyword::In, "于"),
        (Keyword::Return, "返"),
        (Keyword::Break, "停"),
        (Keyword::Continue, "续"),
        (Keyword::True, "真"),
        (Keyword::False, "假"),
        (Keyword::Print, "印"),
        (Keyword::Struct, "构"),
        (Keyword::Enum, "枚举"),
        (Keyword::Trait, "特性"),
        (Keyword::Impl, "实现"),
        (Keyword::Import, "导入"),
        (Keyword::Extern, "外部"),
        (Keyword::Match, "匹配"),
        (Keyword::TypeInt, "整"),
        (Keyword::TypeBool, "布"),
        (Keyword::TypeString, "串"),
        (Keyword::TypeFloat, "浮"),
    ],
};

/// A mixed variant: conventional English control-flow words plus Chinese type
/// names and the preposition `于`. This is a benchmark hypothesis, not a
/// commitment.
pub const HYBRID: Variant = Variant {
    id: "hy",
    label: "Hybrid keywords",
    compact: false,
    keywords: &[
        (Keyword::Fn, "fn"),
        (Keyword::Let, "let"),
        (Keyword::Mut, "mut"),
        (Keyword::If, "if"),
        (Keyword::Else, "else"),
        (Keyword::While, "while"),
        (Keyword::For, "for"),
        (Keyword::In, "于"),
        (Keyword::Return, "return"),
        (Keyword::Break, "break"),
        (Keyword::Continue, "continue"),
        (Keyword::True, "真"),
        (Keyword::False, "假"),
        (Keyword::Print, "print"),
        (Keyword::Struct, "struct"),
        (Keyword::Enum, "enum"),
        (Keyword::Trait, "trait"),
        (Keyword::Impl, "impl"),
        (Keyword::Import, "import"),
        (Keyword::Extern, "extern"),
        (Keyword::Match, "match"),
        (Keyword::TypeInt, "整"),
        (Keyword::TypeBool, "bool"),
        (Keyword::TypeString, "串"),
        (Keyword::TypeFloat, "float"),
    ],
};

pub fn variants() -> &'static [&'static Variant] {
    &[&EN, &ZH, &HYBRID]
}

/// The compact card agents should be given instead of the full spec. Keep it
/// under ~600 characters: it is charged on every fresh session.
pub const CHEATSHEET_ZH: &str = "\
Xuan(zh) cheat sheet
fn=函 let=令 let-mut=设 if=若 else=否则 while=当 for=逐 in=于 return=返 print=印 struct=构 enum=枚举 match=匹配 int=整 bool=布 string=串 float=浮
Types 整 布 串 浮 [整] {串:整} 结果[串] fn(整)->整; 设/令 mutable; newline/; ends stmt; last expr returns.
若 c { } 否则 { }; 当 c { }; 逐 x 于 xs { }; 逐 k,v 于 m { }; 于 0..n / 0..=n.
构 P{x:整}; P{x:1}; p.x=2; xs[0]=9; {\"a\":1}; m[\"a\"]=1; [] needs type; 枚 E{A,B(浮)}; E::A.
Calls: 长 推 字 分 合 转串 修 含 转整 词 片 拼 重 求和 排序 排序按 过滤 映射 归约 查找 位置; 置 有 取值 删 键 值; 好 错 解包 解包或; \"a{x}\"; s[1..3].
匹配 e { E::A => {} _ => {} }. IO: 参数 读文件 写文件 读行 环境 退出 误印; 导入 \"x.xn\". JSON 解JSON 串JSON; 现在 ISO时间.
";

pub const CHEATSHEET_EN: &str = "\
Basan grammar card (verified micro-modules -> Rust)
fn clamp(x: int, lo: int, hi: int) -> int
  requires lo <= hi
  ensures result >= lo && result <= hi
{ if x < lo { return lo } if x > hi { return hi } x }
CLI: basan verify file.bsn [--json]; basan emit file.bsn [--out mod.rs].
Syntax: fn/let/if/else/while/for/match/return/print; newline/; ends stmt; last expr returns.
Types: int float bool string [T] {K:V} Result[T] Json fn(T)->R; struct P{x:int}; enum E{A,B(int)}.
Builtins: len push abs min max sort sum reverse split join trim ok err unwrap json_parse json_decode.
";

pub const CHEATSHEET_HY: &str = "\
Xuan(hy) grammar card
fn f(xs: [整]) -> 整 { let mut t = 0
  for x 于 xs { t = t + x }
  t }
let/let mut, if/else, while; 0..n / 0..=n; print e; return e; locals mutable.
Types 整 bool 串 浮 [整] {串: 整} Result[整] fn(整)->整; struct P { x: 整 }; P { x: 1 }; p.x = 2; xs[0] = 9; {\"a\": 1}; m[\"a\"] = 1; enum E { A, B(浮) }; E::A.
get/has/set/delete/keys/values, ok/err/unwrap/unwrap_or/error, 映射 过滤 归约 fn(x){x}, r?; main may return Result; newline/; ends stmts.
match e { E::A => {} _ => {} }; \"a{x}\"; s[1..3]. I/O: 参数 读文件 写文件 有文件 读行 环境 退出 误印 (Result); 导入 \"x.xn\". JSON 解JSON 串JSON; 现在 ISO时间.
";

pub fn variant(id: &str) -> Option<&'static Variant> {
    variants().iter().copied().find(|v| v.id == id)
}

/// Builtins are plain function names, not keywords. Chinese offers short
/// aliases so a Chinese program does not have to switch scripts for `push`,
/// `len`, `char_at` and `to_string`. English spellings stay valid everywhere.
pub fn canonical_builtin(word: &str) -> Option<&'static str> {
    match word {
        "push" | "推" | "追加" | "添加" => Some("push"),
        "len" | "长" | "length" | "size" | "长度" | "字数" | "词数" => Some("len"),
        "char_at" | "字" | "字符" | "取" => Some("char_at"),
        "range" | "列" => Some("range"),
        "to_string" | "转串" => Some("to_string"),
        "split" | "分" | "切" | "分割" | "拆" | "切开" => Some("split"),
        "join" | "合" | "连接" | "拼合" => Some("join"),
        "trim" | "修" | "去空格" | "修剪" | "修整" | "裁" | "裁切" => Some("trim"),
        "contains" | "含" | "包含" => Some("contains"),
        "starts_with" | "始" => Some("starts_with"),
        "ends_with" | "末" => Some("ends_with"),
        "to_int" | "转整" | "转整数" => Some("to_int"),
        "to_float" | "转浮" | "转小数" => Some("to_float"),
        "str_reverse" | "倒串" | "反转" => Some("str_reverse"),
        "replace" | "换" | "替换" => Some("replace"),
        "upper" | "升" | "大写" => Some("upper"),
        "lower" | "降" | "小写" => Some("lower"),
        "abs" | "绝" | "绝对值" => Some("abs"),
        "min" | "小" | "最小" => Some("min"),
        "max" | "大" | "最大" => Some("max"),
        "get" | "取值" | "取键" | "读取" => Some("get"),
        "set" | "置" | "设键" | "置入" => Some("set"),
        "has" | "有" | "含键" | "存在" => Some("has"),
        "delete" | "remove" | "删" | "删除" => Some("delete"),
        "keys" | "键" => Some("keys"),
        "values" | "值" => Some("values"),
        "ok" | "好" => Some("ok"),
        "err" | "错" => Some("err"),
        "is_ok" | "成功" => Some("is_ok"),
        "is_err" | "失败" => Some("is_err"),
        "unwrap" | "解包" => Some("unwrap"),
        "unwrap_or" | "解包或" => Some("unwrap_or"),
        "error" | "错误" => Some("error"),
        "args" | "参数" => Some("args"),
        "read_file" | "读文件" => Some("read_file"),
        "write_file" | "写文件" => Some("write_file"),
        "append_file" | "追加文件" => Some("append_file"),
        "file_exists" | "有文件" => Some("file_exists"),
        "read_line" | "读行" => Some("read_line"),
        "read_all" | "读全部" => Some("read_all"),
        "env" | "环境" => Some("env"),
        "exit" | "退出" => Some("exit"),
        "eprint" | "误印" => Some("eprint"),
        "map" | "映射" => Some("map"),
        "filter" | "过滤" | "筛选" => Some("filter"),
        "reduce" | "归约" | "聚合" => Some("reduce"),
        "assert" | "断言" => Some("assert"),
        "assert_eq" | "断言等" => Some("assert_eq"),
        "sort" | "排序" | "升序" => Some("sort"),
        "sort_by" | "排序按" => Some("sort_by"),
        "find" | "查找" => Some("find"),
        "index_of" | "位置" => Some("index_of"),
        "lines" | "分行" => Some("lines"),
        "words" | "词" | "分词" | "词列" => Some("words"),
        "slice" | "片" | "切片" => Some("slice"),
        "concat" | "拼" | "拼接" => Some("concat"),
        "repeat" | "重复" | "重" => Some("repeat"),
        "sum" | "求和" | "和" => Some("sum"),
        "reverse" | "倒序" => Some("reverse"),
        "json_parse" | "解JSON" | "解析JSON" => Some("json_parse"),
        "json_decode" | "解JSON为" | "解JSON成" => Some("json_decode"),
        "json_stringify" | "串JSON" | "编码JSON" => Some("json_stringify"),
        "json_pretty" | "JSON美" | "美化JSON" => Some("json_pretty"),
        "json_type" | "JSON类" | "JSON类型" | "类" => Some("json_type"),
        "json_get" | "JSON取" | "JSON取值" => Some("json_get"),
        "json_at" | "JSON项" | "JSON索引" => Some("json_at"),
        "json_len" | "JSON长" | "JSON长度" => Some("json_len"),
        "json_has" | "JSON有" => Some("json_has"),
        "json_keys" | "JSON键" => Some("json_keys"),
        "json_path" | "JSON路径" | "JSON路" => Some("json_path"),
        "json_path_has" | "JSON有路" | "JSON路径有" => Some("json_path_has"),
        "json_path_set" | "JSON设路" | "JSON路径设" => Some("json_path_set"),
        "json_int" | "JSON整数" => Some("json_int"),
        "json_float" | "JSON小数" => Some("json_float"),
        "json_str" | "JSON文本" => Some("json_str"),
        "json_bool" | "JSON布尔" => Some("json_bool"),
        "json_as_int" | "JSON转整" | "JSON取整" => Some("json_as_int"),
        "json_as_float" | "JSON转浮" => Some("json_as_float"),
        "json_as_str" | "JSON转串" | "JSON串" | "JSON取串" => Some("json_as_str"),
        "json_as_bool" | "JSON转真假" | "JSON取布" => Some("json_as_bool"),
        "json_null" | "JSON空" => Some("json_null"),
        "json_array" | "JSON列" => Some("json_array"),
        "json_object" | "JSON表" => Some("json_object"),
        "now" | "现在" => Some("now"),
        "now_ms" | "现在毫秒" => Some("now_ms"),
        "sleep" | "等待" => Some("sleep"),
        "iso_time" | "ISO时间" => Some("iso_time"),
        "iso_date" | "ISO日期" => Some("iso_date"),
        "clock_time" | "时钟" => Some("clock_time"),
        "timezone_offset" | "时区偏移" | "时差" => Some("timezone_offset"),
        "local_time" | "本地时间" => Some("local_time"),
        "local_date" | "本地日期" => Some("local_date"),
        "local_clock" | "本地时钟" => Some("local_clock"),
        "unix_time" | "时间戳" => Some("unix_time"),
        _ => None,
    }
}

pub fn is_builtin(word: &str) -> bool {
    canonical_builtin(word).is_some()
}

/// The Chinese formatter spells the result type `结果`.
pub fn result_type_spell(variant: &Variant) -> &'static str {
    if variant.id == "zh" {
        "结果"
    } else {
        "Result"
    }
}

/// Spelling the formatter and prompt should use for a canonical builtin name.
pub fn builtin_spell(variant: &Variant, canonical: &str) -> String {
    if variant.id == "zh" {
        match canonical {
            "push" => return "推".to_string(),
            "len" => return "长".to_string(),
            "char_at" => return "字".to_string(),
            "to_string" => return "转串".to_string(),
            "split" => return "分".to_string(),
            "join" => return "合".to_string(),
            "trim" => return "修".to_string(),
            "contains" => return "含".to_string(),
            "starts_with" => return "始".to_string(),
            "ends_with" => return "末".to_string(),
            "to_int" => return "转整".to_string(),
            "to_float" => return "转浮".to_string(),
            "str_reverse" => return "倒串".to_string(),
            "replace" => return "换".to_string(),
            "upper" => return "升".to_string(),
            "lower" => return "降".to_string(),
            "abs" => return "绝".to_string(),
            "min" => return "小".to_string(),
            "max" => return "大".to_string(),
            "get" => return "取值".to_string(),
            "set" => return "置".to_string(),
            "has" => return "有".to_string(),
            "delete" => return "删".to_string(),
            "keys" => return "键".to_string(),
            "values" => return "值".to_string(),
            "ok" => return "好".to_string(),
            "err" => return "错".to_string(),
            "is_ok" => return "成功".to_string(),
            "is_err" => return "失败".to_string(),
            "unwrap" => return "解包".to_string(),
            "unwrap_or" => return "解包或".to_string(),
            "error" => return "错误".to_string(),
            "args" => return "参数".to_string(),
            "read_file" => return "读文件".to_string(),
            "write_file" => return "写文件".to_string(),
            "append_file" => return "追加文件".to_string(),
            "file_exists" => return "有文件".to_string(),
            "read_line" => return "读行".to_string(),
            "read_all" => return "读全部".to_string(),
            "env" => return "环境".to_string(),
            "exit" => return "退出".to_string(),
            "eprint" => return "误印".to_string(),
            "map" => return "映射".to_string(),
            "filter" => return "过滤".to_string(),
            "reduce" => return "归约".to_string(),
            "assert" => return "断言".to_string(),
            "assert_eq" => return "断言等".to_string(),
            "sort" => return "排序".to_string(),
            "sort_by" => return "排序按".to_string(),
            "find" => return "查找".to_string(),
            "index_of" => return "位置".to_string(),
            "lines" => return "分行".to_string(),
            "words" => return "词".to_string(),
            "slice" => return "片".to_string(),
            "concat" => return "拼".to_string(),
            "repeat" => return "重复".to_string(),
            "sum" => return "求和".to_string(),
            "reverse" => return "倒序".to_string(),
            "json_parse" => return "解JSON".to_string(),
            "json_stringify" => return "串JSON".to_string(),
            "json_pretty" => return "JSON美".to_string(),
            "json_type" => return "JSON类".to_string(),
            "json_get" => return "JSON取".to_string(),
            "json_at" => return "JSON项".to_string(),
            "json_len" => return "JSON长".to_string(),
            "json_has" => return "JSON有".to_string(),
            "json_keys" => return "JSON键".to_string(),
            "json_path" => return "JSON路径".to_string(),
            "json_path_has" => return "JSON有路".to_string(),
            "json_path_set" => return "JSON设路".to_string(),
            "json_int" => return "JSON整数".to_string(),
            "json_float" => return "JSON小数".to_string(),
            "json_str" => return "JSON文本".to_string(),
            "json_bool" => return "JSON布尔".to_string(),
            "json_as_int" => return "JSON转整".to_string(),
            "json_as_float" => return "JSON转浮".to_string(),
            "json_as_str" => return "JSON转串".to_string(),
            "json_as_bool" => return "JSON转真假".to_string(),
            "json_null" => return "JSON空".to_string(),
            "json_array" => return "JSON列".to_string(),
            "json_object" => return "JSON表".to_string(),
            "now" => return "现在".to_string(),
            "now_ms" => return "现在毫秒".to_string(),
            "sleep" => return "等待".to_string(),
            "iso_time" => return "ISO时间".to_string(),
            "iso_date" => return "ISO日期".to_string(),
            "clock_time" => return "时钟".to_string(),
            "timezone_offset" => return "时区偏移".to_string(),
            "local_time" => return "本地时间".to_string(),
            "local_date" => return "本地日期".to_string(),
            "local_clock" => return "本地时钟".to_string(),
            "unix_time" => return "时间戳".to_string(),
            _ => {}
        }
    }
    canonical.to_string()
}

/// Resolve a word against all variants. Exact, whole-token matching only.
pub fn lookup(word: &str) -> Option<Keyword> {
    // Natural Chinese truth words. `否` cannot be `else` for this reason;
    // the Chinese `else` is the two-character `否则`.
    if word == "是" {
        return Some(Keyword::True);
    }
    if word == "否" {
        return Some(Keyword::False);
    }
    // Natural synonyms models use even when the card says otherwise.
    if word == "归" || word == "返回" || word == "回" {
        return Some(Keyword::Return);
    }
    if word == "如" || word == "如果" {
        return Some(Keyword::If);
    }
    if word == "不然" {
        return Some(Keyword::Else);
    }
    if word == "打印" || word == "输出" {
        return Some(Keyword::Print);
    }
    if word == "断" || word == "跳出" || word == "停止" {
        return Some(Keyword::Break);
    }
    if word == "继续" || word == "继" {
        return Some(Keyword::Continue);
    }
    if word == "枚" {
        return Some(Keyword::Enum);
    }
    if word == "匹" || word == "配" || word == "配对" {
        return Some(Keyword::Match);
    }
    if word == "结构性" || word == "特征" {
        return Some(Keyword::Trait);
    }
    if word == "use" || word == "引入" || word == "引" || word == "使用" {
        return Some(Keyword::Import);
    }
    for v in variants() {
        for (kw, spelling) in v.keywords {
            if *spelling == word {
                return Some(*kw);
            }
        }
    }
    None
}

/// `设` is a compact spelling of `令 变`. The lexer expands it into the two
/// canonical tokens, so the parser, checker and IR never see a new construct.
pub fn is_compact_mut(word: &str) -> bool {
    word == "设"
}

/// True if the word is reserved in any variant. Reserved words cannot be
/// identifiers, which keeps the union grammar unambiguous.
pub fn is_reserved(word: &str) -> bool {
    lookup(word).is_some() || is_compact_mut(word)
}
