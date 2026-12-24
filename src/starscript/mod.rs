//! Starscript 0.2.5 (`org.meteordev.starscript`), the text language Meteor's HUD, chat and
//! macro messages are written in: values, the machine that runs a script and the standard library.
pub mod meteor;
pub mod parser;

use mod_api::ClientHost;
use std::collections::BTreeMap;
use std::cell::RefCell;
use std::rc::Rc;

pub use parser::{Error, Expr, Kind, Parsed, Semantic, compile, parse, semantic_tokens};

/// `StarscriptError`: what went wrong while running.
pub type Fault = String;
pub type Supplier = Rc<dyn Fn(&dyn ClientHost) -> Value>;
pub type Function = Rc<dyn Fn(&mut Vm, usize) -> Result<Value, Fault>>;

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(f64),
    String(Rc<str>),
    Function(Function),
    Map(ValueMap),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.type_name())
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            (Value::Map(a), Value::Map(b)) => Rc::ptr_eq(&a.0, &b.0),
            _ => false,
        }
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}
impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Number(v)
    }
}
impl From<f32> for Value {
    fn from(v: f32) -> Self {
        Value::Number(v as f64)
    }
}
impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Number(v as f64)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::String(v.into())
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::String(v.into())
    }
}
impl From<ValueMap> for Value {
    fn from(v: ValueMap) -> Self {
        Value::Map(v)
    }
}

impl Value {
    pub fn string(s: impl Into<Rc<str>>) -> Value {
        Value::String(s.into())
    }
    pub fn is_function(&self) -> bool {
        matches!(self, Value::Function(_))
    }
    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Null | Value::Bool(false))
    }
    fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "Null",
            Value::Bool(_) => "Boolean",
            Value::Number(_) => "Number",
            Value::String(_) => "String",
            Value::Function(_) => "Function",
            Value::Map(_) => "Map",
        }
    }
    /// `Value.toString`.
    pub fn text(&self, host: &dyn ClientHost) -> Rc<str> {
        match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string().into(),
            Value::Number(n) if n % 1.0 == 0.0 => (*n as i32).to_string().into(),
            Value::Number(n) => double_to_string(*n).into(),
            Value::String(s) => s.clone(),
            Value::Function(_) => "<function>".into(),
            Value::Map(m) => m.raw("_toString").map_or("<map>".into(), |s| s(host).text(host)),
        }
    }
}

/// `Double.toString`.
pub fn double_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let size = n.abs();
    if size == 0.0 || (1e-3..1e7).contains(&size) {
        return format!("{n:?}");
    }
    let text = format!("{n:e}");
    match text.split_once('e') {
        Some((digits, exponent)) if !digits.contains('.') => format!("{digits}.0E{exponent}"),
        _ => text.replace('e', "E"),
    }
}

/// `ValueMap`: names with dots reach into child maps.
#[derive(Clone, Default)]
pub struct ValueMap(Rc<RefCell<BTreeMap<String, Supplier>>>);

impl ValueMap {
    pub fn supply(&self, name: &str, get: impl Fn(&dyn ClientHost) -> Value + 'static) -> &Self {
        self.0.borrow_mut().insert(name.to_owned(), Rc::new(get));
        self
    }
    pub fn set(&self, name: &str, value: impl Into<Value>) -> &Self {
        let value = value.into();
        self.supply(name, move |_| value.clone())
    }
    pub fn function(&self, name: &str, run: impl Fn(&mut Vm, usize) -> Result<Value, Fault> + 'static) -> &Self {
        self.set(name, Value::Function(Rc::new(run)))
    }
    pub fn raw(&self, name: &str) -> Option<Supplier> {
        self.0.borrow().get(name).cloned()
    }
    fn get(&self, name: &str, host: &dyn ClientHost) -> Value {
        self.raw(name).map_or(Value::Null, |s| s(host))
    }
    pub fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
}

/// One instruction; the `u8`s are places in [`Script::constants`].
#[derive(Clone, Debug)]
pub enum Op {
    Constant(u8),
    Null,
    True,
    False,
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Power,
    BitwiseAnd,
    BitwiseOr,
    BitwiseXor,
    LeftShift,
    RightShift,
    UnsignedRightShift,
    AddConstant(u8),
    Pop,
    Not,
    Negate,
    BitwiseNot,
    Equals,
    NotEquals,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    Variable(u8),
    Get(u8),
    Call(usize),
    Jump(usize),
    JumpIfTrue(usize),
    JumpIfFalse(usize),
    Section(i32),
    Append,
    ConstantAppend(u8),
    VariableAppend(u8),
    GetAppend(u8),
    CallAppend(usize),
    VariableGet(u8, u8),
    VariableGetAppend(u8, u8),
}

#[derive(Clone, Default, Debug)]
pub struct Script {
    pub code: Vec<Op>,
    pub constants: Vec<Value>,
}

impl Script {
    fn at(&self, i: u8) -> Value {
        self.constants[i as usize].clone()
    }
    fn name(&self, i: u8) -> Rc<str> {
        match &self.constants[i as usize] {
            Value::String(s) => s.clone(),
            _ => "".into(),
        }
    }
}

/// A piece of the output, with the colour index it was written under.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub index: i32,
    pub text: String,
}

/// The machine's stack, which functions take their arguments from.
pub struct Vm<'a> {
    pub host: &'a dyn ClientHost,
    stack: Vec<Value>,
}

impl Vm<'_> {
    pub fn pop(&mut self) -> Result<Value, Fault> {
        self.stack.pop().ok_or_else(|| "Stack underflow.".to_owned())
    }
    fn peek(&self, offset: usize) -> Value {
        self.stack.iter().rev().nth(offset).cloned().unwrap_or_default()
    }
    pub fn pop_number(&mut self, message: &str) -> Result<f64, Fault> {
        match self.pop()? {
            Value::Number(n) => Ok(n),
            _ => Err(message.to_owned()),
        }
    }
    pub fn pop_string(&mut self, message: &str) -> Result<Rc<str>, Fault> {
        match self.pop()? {
            Value::String(s) => Ok(s),
            _ => Err(message.to_owned()),
        }
    }
    fn numbers(&mut self, message: &str, f: impl Fn(f64, f64) -> Value) -> Result<(), Fault> {
        let (b, a) = (self.pop()?, self.pop()?);
        let (Value::Number(a), Value::Number(b)) = (a, b) else { return Err(message.to_owned()) };
        self.stack.push(f(a, b));
        Ok(())
    }
    fn bits(&mut self, f: impl Fn(i64, i64) -> i64) -> Result<(), Fault> {
        self.numbers("This operation requires 2 numbers.", |a, b| Value::Number(f(a as i64, b as i64) as f64))
    }
    fn compare(&mut self, f: impl Fn(f64, f64) -> bool) -> Result<(), Fault> {
        self.numbers("This operation requires 2 numbers.", |a, b| Value::Bool(f(a, b)))
    }
    fn add(&mut self, a: Value, b: Value) -> Result<(), Fault> {
        self.stack.push(match (&a, &b) {
            (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
            (Value::String(a), b) => format!("{a}{}", b.text(self.host)).into(),
            _ => return Err("Can only add 2 numbers or 1 string and other value.".to_owned()),
        });
        Ok(())
    }
    fn call(&mut self, args: usize) -> Result<Value, Fault> {
        let callee = self.peek(args);
        let Value::Function(f) = &callee else {
            return Err(format!("Tried to call a {}, can only call functions.", callee.type_name()));
        };
        let result = f(self, args)?;
        self.pop()?;
        Ok(result)
    }
}

fn field(value: &Value, name: &str, host: &dyn ClientHost) -> Value {
    match value {
        Value::Map(m) => m.get(name, host),
        _ => Value::Null,
    }
}

/// `Starscript.run`: the text in sections, the last one always there.
pub fn run(script: &Script, globals: &ValueMap, host: &dyn ClientHost) -> Result<Vec<Section>, Fault> {
    let mut vm = Vm { host, stack: Vec::new() };
    let mut sections = Vec::new();
    let mut out = String::new();
    let mut index = 0;
    let mut ip = 0;
    while let Some(op) = script.code.get(ip) {
        ip += 1;
        match *op {
            Op::Constant(i) => vm.stack.push(script.at(i)),
            Op::Null => vm.stack.push(Value::Null),
            Op::True => vm.stack.push(Value::Bool(true)),
            Op::False => vm.stack.push(Value::Bool(false)),
            Op::Add => {
                let (b, a) = (vm.pop()?, vm.pop()?);
                vm.add(a, b)?;
            }
            Op::Subtract => vm.numbers("Can only subtract 2 numbers.", |a, b| Value::Number(a - b))?,
            Op::Multiply => vm.numbers("Can only multiply 2 numbers.", |a, b| Value::Number(a * b))?,
            Op::Divide => vm.numbers("Can only divide 2 numbers.", |a, b| Value::Number(a / b))?,
            Op::Modulo => vm.numbers("Can only modulo 2 numbers.", |a, b| Value::Number(a % b))?,
            Op::Power => vm.numbers("Can only power 2 numbers.", |a, b| Value::Number(a.powf(b)))?,
            Op::BitwiseAnd => vm.bits(|a, b| a & b)?,
            Op::BitwiseOr => vm.bits(|a, b| a | b)?,
            Op::BitwiseXor => vm.bits(|a, b| a ^ b)?,
            // Java shifts by the low six bits
            Op::LeftShift => vm.bits(|a, b| a.wrapping_shl(b as u32))?,
            Op::RightShift => vm.bits(|a, b| a.wrapping_shr(b as u32))?,
            Op::UnsignedRightShift => vm.bits(|a, b| (a as u64).wrapping_shr(b as u32) as i64)?,
            Op::AddConstant(i) => {
                let a = vm.pop()?;
                vm.add(a, script.at(i))?;
            }
            Op::Pop => {
                vm.pop()?;
            }
            Op::Not => {
                let v = vm.pop()?;
                vm.stack.push(Value::Bool(!v.truthy()));
            }
            Op::Negate => {
                let n = vm.pop_number("This operation requires a number.")?;
                vm.stack.push(Value::Number(-n));
            }
            Op::BitwiseNot => {
                let n = vm.pop_number("This operation requires a number.")?;
                vm.stack.push(Value::Number(!(n as i64) as f64));
            }
            Op::Equals | Op::NotEquals => {
                let same = vm.pop()? == vm.pop()?;
                vm.stack.push(Value::Bool(same == matches!(op, Op::Equals)));
            }
            Op::Greater => vm.compare(|a, b| a > b)?,
            Op::GreaterEqual => vm.compare(|a, b| a >= b)?,
            Op::Less => vm.compare(|a, b| a < b)?,
            Op::LessEqual => vm.compare(|a, b| a <= b)?,
            Op::Variable(i) => vm.stack.push(globals.get(&script.name(i), host)),
            Op::Get(i) => {
                let v = vm.pop()?;
                vm.stack.push(field(&v, &script.name(i), host));
            }
            Op::Call(args) => {
                let v = vm.call(args)?;
                vm.stack.push(v);
            }
            Op::Jump(to) => ip = to,
            Op::JumpIfTrue(to) if vm.peek(0).truthy() => ip = to,
            Op::JumpIfFalse(to) if !vm.peek(0).truthy() => ip = to,
            Op::JumpIfTrue(_) | Op::JumpIfFalse(_) => {}
            Op::Section(next) => {
                sections.push(Section { index, text: std::mem::take(&mut out) });
                index = next;
            }
            Op::Append => out.push_str(&vm.pop()?.text(host)),
            Op::ConstantAppend(i) => out.push_str(&script.at(i).text(host)),
            Op::VariableAppend(i) => out.push_str(&globals.get(&script.name(i), host).text(host)),
            Op::GetAppend(i) => {
                let v = vm.pop()?;
                out.push_str(&field(&v, &script.name(i), host).text(host));
            }
            Op::CallAppend(args) => out.push_str(&vm.call(args)?.text(host)),
            Op::VariableGet(a, b) => {
                let v = globals.get(&script.name(a), host);
                vm.stack.push(field(&v, &script.name(b), host));
            }
            Op::VariableGetAppend(a, b) => match globals.get(&script.name(a), host) {
                Value::Map(m) => out.push_str(&m.get(&script.name(b), host).text(host)),
                // Java leaves the null on the stack and writes nothing
                _ => vm.stack.push(Value::Null),
            },
        }
    }
    sections.push(Section { index, text: out });
    Ok(sections)
}

/// `Starscript.getCompletions`: the names that fit at `position`, and whether each is a function.
pub fn completions(source: &str, position: usize, globals: &ValueMap, host: &dyn ClientHost, found: &mut dyn FnMut(&str, bool)) {
    let chars: Vec<char> = source.chars().collect();
    let parsed = parse(source);
    let mut c = Completer { chars: &chars, position, globals, host, found };
    for e in &parsed.exprs {
        c.expr(e);
    }
    for e in parsed.errors.iter().filter_map(|e| e.expr.as_ref()) {
        c.expr(e);
    }
}

struct Completer<'a> {
    chars: &'a [char],
    position: usize,
    globals: &'a ValueMap,
    host: &'a dyn ClientHost,
    found: &'a mut dyn FnMut(&str, bool),
}

impl Completer<'_> {
    fn offer(&mut self, map: &ValueMap, from: usize) {
        let start: String = self.chars.get(from..self.position).unwrap_or_default().iter().collect();
        for key in map.keys().iter().filter(|k| !k.starts_with('_') && k.starts_with(&start)) {
            (self.found)(key, map.get(key, self.host).is_function());
        }
    }
    fn expr(&mut self, e: &Expr) {
        if self.position < e.start || (self.position > e.end && self.position != self.chars.len()) {
            return;
        }
        match &e.kind {
            Kind::Variable(_) => return self.offer(self.globals, e.start),
            Kind::Get(name) if self.position >= e.end - name.chars().count() => {
                if let Some(Value::Map(m)) = self.resolve(&e.children[0]) {
                    self.offer(&m, e.children[0].end + 1);
                }
                return;
            }
            Kind::Block if e.children.is_empty() => return self.offer(self.globals, self.position),
            _ => {}
        }
        for child in &e.children {
            self.expr(child);
        }
    }
    fn resolve(&self, e: &Expr) -> Option<Value> {
        match &e.kind {
            Kind::Variable(name) => self.globals.raw(name).map(|s| s(self.host)),
            Kind::Get(name) => match self.resolve(&e.children[0])? {
                Value::Map(m) => m.raw(name).map(|s| s(self.host)),
                _ => None,
            },
            _ => None,
        }
    }
}

/// `Math.round`.
pub fn java_round(n: f64) -> i64 {
    (n + 0.5).floor() as i64
}

fn arguments(name: &str, got: usize, wanted: usize) -> Result<(), Fault> {
    if got == wanted {
        return Ok(());
    }
    let s = if wanted == 1 { "" } else { "s" };
    Err(format!("{name}() requires {wanted} argument{s}, got {got}."))
}

fn rounded(vm: &mut Vm, args: usize) -> Result<f64, Fault> {
    match args {
        1 => Ok(java_round(vm.pop_number("Argument to round() needs to be a number.")?) as f64),
        2 => {
            let b = vm.pop_number("Second argument to round() needs to be a number.")?;
            let a = vm.pop_number("First argument to round() needs to be a number.")?;
            let x = 10f64.powi(b as i32);
            Ok(java_round(a * x) as f64 / x)
        }
        _ => Err(format!("round() requires 1 or 2 arguments, got {args}.")),
    }
}

/// `StandardLib.init`. The clock's `time` is Meteor's own, set over the library's.
pub fn standard_library(ss: &ValueMap) {
    ss.set("PI", std::f64::consts::PI);
    ss.supply("date", |_| {
        let t = crate::utils::local_time();
        format!("{:02}. {:02}. {:04}", t.day, t.month, t.year).into()
    });
    ss.function("round", |vm, n| rounded(vm, n).map(Value::Number));
    ss.function("roundToString", |vm, n| rounded(vm, n).map(|v| double_to_string(v).into()));
    let one = |name: &'static str, f: fn(f64) -> f64| {
        ss.function(name, move |vm, n| {
            arguments(name, n, 1)?;
            Ok(f(vm.pop_number(&format!("Argument to {name}() needs to be a number."))?).into())
        });
    };
    one("floor", f64::floor);
    one("ceil", f64::ceil);
    one("abs", f64::abs);
    ss.function("random", |vm, n| match n {
        0 => Ok(crate::utils::random().into()),
        2 => {
            let max = vm.pop_number("Second argument to random() needs to be a number.")?;
            let min = vm.pop_number("First argument to random() needs to be a number.")?;
            Ok((min + (max - min) * crate::utils::random()).into())
        }
        _ => Err(format!("random() requires 0 or 2 arguments, got {n}.")),
    });
    ss.function("string", |vm, n| {
        arguments("string", n, 1)?;
        let v = vm.pop()?;
        Ok(Value::String(v.text(vm.host)))
    });
    let case = |name: &'static str, f: fn(&str) -> String| {
        ss.function(name, move |vm, n| {
            arguments(name, n, 1)?;
            Ok(f(&vm.pop_string(&format!("Argument to {name}() needs to be a string."))?).into())
        });
    };
    case("toUpper", str::to_uppercase);
    case("toLower", str::to_lowercase);
    ss.function("contains", |vm, n| {
        // the Java message names replace()
        arguments("replace", n, 2)?;
        let search = vm.pop_string("Second argument to contains() needs to be a string.")?;
        let string = vm.pop_string("First argument to contains() needs to be a string.")?;
        Ok(string.contains(&*search).into())
    });
    ss.function("replace", |vm, n| {
        arguments("replace", n, 3)?;
        let to = vm.pop_string("Third argument to replace() needs to be a string.")?;
        let from = vm.pop_string("Second argument to replace() needs to be a string.")?;
        let string = vm.pop_string("First argument to replace() needs to be a string.")?;
        Ok(string.replace(&*from, &to).into())
    });
    ss.function("pad", |vm, n| {
        arguments("pad", n, 2)?;
        let width = vm.pop_number("Second argument to pad() needs to be a number.")? as i32;
        let text = vm.pop()?.text(vm.host);
        let gap = (width.unsigned_abs() as usize).saturating_sub(text.encode_utf16().count());
        let gap = " ".repeat(gap);
        Ok(if width >= 0 { format!("{gap}{text}") } else { format!("{text}{gap}") }.into())
    });
}

#[cfg(test)]
mod tests;
