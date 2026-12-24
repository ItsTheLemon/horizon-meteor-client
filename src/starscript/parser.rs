//! `org.meteordev.starscript.compiler`: `Lexer`, `Parser`, `Expr` and `Compiler` (Starscript 0.2.5).
use super::{Op, Script, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    String,
    Identifier,
    Number,
    Null,
    True,
    False,
    And,
    Or,
    EqualEqual,
    BangEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    Plus,
    Minus,
    Star,
    Slash,
    Percentage,
    UpArrow,
    Bang,
    Dot,
    Comma,
    QuestionMark,
    Colon,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    Section,
    Ampersand,
    VBar,
    Tilde,
    DoubleUpArrow,
    DoubleGreater,
    TripleGreater,
    DoubleLess,
    Error,
    Eof,
}

/// Names a variable can't have.
pub const KEYWORDS: [&str; 5] = ["null", "true", "false", "and", "or"];

pub struct Lexer<'a> {
    source: &'a [char],
    pub token: Token,
    pub lexeme: String,
    line: i32,
    character: i32,
    ch: char,
    pub start: usize,
    pub current: usize,
    depth: i32,
}

fn is_alpha(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a [char]) -> Self {
        Lexer { source, token: Token::Eof, lexeme: String::new(), line: 1, character: -1, ch: '\0', start: 0, current: 0, depth: 0 }
    }
    pub fn next(&mut self) {
        self.start = self.current;
        if self.at_end() {
            return self.create(Token::Eof);
        }
        if self.depth > 0 {
            self.expression();
        } else {
            self.text();
        }
    }
    fn expression(&mut self) {
        self.skip_whitespace();
        if self.at_end() {
            return self.create(Token::Eof);
        }
        let c = self.advance();
        if c.is_ascii_digit() || (c == '-' && self.peek().is_ascii_digit()) {
            return self.number();
        }
        if is_alpha(c) {
            return self.identifier();
        }
        let token = match c {
            '\'' | '"' => return self.string(c),
            '=' if self.matches('=') => Token::EqualEqual,
            '!' if self.matches('=') => Token::BangEqual,
            '!' => Token::Bang,
            '>' if self.matches('=') => Token::GreaterEqual,
            '>' if self.matches('>') => {
                if self.matches('>') { Token::TripleGreater } else { Token::DoubleGreater }
            }
            '>' => Token::Greater,
            '<' if self.matches('=') => Token::LessEqual,
            '<' if self.matches('<') => Token::DoubleLess,
            '<' => Token::Less,
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percentage,
            '^' if self.matches('^') => Token::DoubleUpArrow,
            '^' => Token::UpArrow,
            '.' => Token::Dot,
            ',' => Token::Comma,
            '?' => Token::QuestionMark,
            ':' => Token::Colon,
            '(' => Token::LeftParen,
            ')' => Token::RightParen,
            '{' => {
                self.depth += 1;
                Token::LeftBrace
            }
            '}' => {
                self.depth -= 1;
                Token::RightBrace
            }
            '#' => return self.section(),
            '&' => Token::Ampersand,
            '|' => Token::VBar,
            '~' => Token::Tilde,
            _ => return self.create_with(Token::Error, "Unexpected character.".to_owned()),
        };
        self.create(token);
    }
    fn text(&mut self) {
        let c = self.advance();
        if c == '\n' {
            self.line += 1;
        }
        if starts_expression(c, self.peek()) {
            self.depth += 1;
            self.create(Token::LeftBrace);
        } else if starts_section(c, self.peek()) {
            self.section();
        } else {
            while !self.at_end() && !starts_expression(self.peek(), self.peek_next()) && !starts_section(self.peek(), self.peek_next()) {
                if self.peek() == '\n' {
                    self.line += 1;
                }
                let advanced = self.advance();
                if (advanced == '{' && self.peek() == '{') || (advanced == '#' && self.peek() == '#') {
                    self.advance();
                }
            }
            self.create(Token::String);
        }
    }
    fn section(&mut self) {
        while self.peek().is_ascii_digit() {
            self.advance();
        }
        let digits = self.source[self.start + 1..self.current].iter().collect();
        self.create_with(Token::Section, digits);
    }
    fn string(&mut self, delimiter: char) {
        let mut out = String::new();
        while !self.at_end() {
            if self.peek() == '\\' {
                self.advance();
                if self.at_end() {
                    return self.create_with(Token::Error, "Unterminated expression.".to_owned());
                }
            } else if self.peek() == delimiter {
                break;
            } else if self.peek() == '\n' {
                self.line += 1;
            }
            out.push(self.advance());
        }
        if self.at_end() {
            self.create_with(Token::Error, "Unterminated expression.".to_owned());
        } else {
            self.advance();
            self.create_with(Token::String, out);
        }
    }
    fn number(&mut self) {
        while self.peek().is_ascii_digit() {
            self.advance();
        }
        if self.peek() == '.' && self.peek_next().is_ascii_digit() {
            self.advance();
            while self.peek().is_ascii_digit() {
                self.advance();
            }
        }
        self.create(Token::Number);
    }
    fn identifier(&mut self) {
        while !self.at_end() && (is_alpha(self.peek()) || self.peek().is_ascii_digit()) {
            self.advance();
        }
        self.create(Token::Identifier);
        self.token = match self.lexeme.as_str() {
            "null" => Token::Null,
            "true" => Token::True,
            "false" => Token::False,
            "and" => Token::And,
            "or" => Token::Or,
            _ => return,
        };
    }
    fn skip_whitespace(&mut self) {
        while !self.at_end() {
            match self.peek() {
                ' ' | '\r' | '\t' => {}
                '\n' => self.line += 1,
                _ => {
                    self.start = self.current;
                    return;
                }
            }
            self.advance();
        }
    }
    pub fn in_expression(&self) -> bool {
        self.depth > 0
    }
    fn create_with(&mut self, token: Token, lexeme: String) {
        self.token = token;
        self.lexeme = lexeme;
    }
    fn create(&mut self, token: Token) {
        let lexeme = self.source[self.start..self.current].iter().collect();
        self.create_with(token, lexeme);
    }
    fn matches(&mut self, expected: char) -> bool {
        let hit = !self.at_end() && self.source[self.current] == expected;
        if hit {
            self.advance();
        }
        hit
    }
    fn advance(&mut self) -> char {
        self.character += 1;
        self.ch = self.source[self.current];
        self.current += 1;
        self.ch
    }
    fn peek(&self) -> char {
        self.source.get(self.current).copied().unwrap_or('\0')
    }
    fn peek_next(&self) -> char {
        self.source.get(self.current + 1).copied().unwrap_or('\0')
    }
    fn at_end(&self) -> bool {
        self.current >= self.source.len()
    }
}

fn starts_expression(a: char, b: char) -> bool {
    a == '{' && b != '{'
}
fn starts_section(a: char, b: char) -> bool {
    a == '#' && b.is_ascii_digit()
}

#[derive(Clone, Debug)]
pub enum Kind {
    Null,
    String(String),
    Number(f64),
    Bool(bool),
    /// No child: a block that failed to parse.
    Block,
    Group,
    Binary(Token),
    Unary(Token),
    Variable(String),
    Get(String),
    /// The callee, then the arguments.
    Call,
    Logical(Token),
    Conditional,
    Section(u8),
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
    pub children: Vec<Expr>,
}

fn node(start: usize, end: usize, kind: Kind, children: Vec<Expr>) -> Expr {
    Expr { start, end, kind, children }
}

#[derive(Clone, Debug)]
pub struct Error {
    pub line: i32,
    pub character: i32,
    pub ch: char,
    pub message: String,
    pub expr: Option<Expr>,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[line {}, character {}] at '{}': {}", self.line, self.character, self.ch, self.message)
    }
}

#[derive(Default)]
pub struct Parsed {
    pub exprs: Vec<Expr>,
    pub errors: Vec<Error>,
}

#[derive(Clone)]
struct Data {
    token: Token,
    lexeme: String,
    start: usize,
    end: usize,
    line: i32,
    character: i32,
    ch: char,
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    previous: Data,
    current: Data,
    depth: i32,
}

type Res<T> = Result<T, Error>;

pub fn parse(source: &str) -> Parsed {
    let chars: Vec<char> = source.chars().collect();
    let empty = Data { token: Token::Null, lexeme: String::new(), start: 0, end: 0, line: 0, character: 0, ch: '\0' };
    let mut p = Parser { lexer: Lexer::new(&chars), previous: empty.clone(), current: empty, depth: 0 };
    let mut out = Parsed::default();
    p.advance();
    while !p.at_end() {
        match p.statement() {
            Ok(e) => out.exprs.push(e),
            Err(e) => {
                out.errors.push(e);
                p.synchronize();
            }
        }
    }
    out
}

impl Parser<'_> {
    fn statement(&mut self) -> Res<Expr> {
        if self.matches(&[Token::Section]) {
            if self.previous.lexeme.is_empty() {
                return Err(self.error("Expected section index.", None));
            }
            let start = self.previous.start;
            let index = self.previous.lexeme.parse::<u32>().unwrap_or(u32::MAX);
            let inner = self.expression()?;
            let expr = node(start, self.previous.end, Kind::Section(index as u8), vec![inner]);
            if index > 255 {
                return Err(self.error("Section index cannot be larger than 255.", Some(expr)));
            }
            return Ok(expr);
        }
        self.expression()
    }
    fn expression(&mut self) -> Res<Expr> {
        self.conditional()
    }
    fn conditional(&mut self) -> Res<Expr> {
        let start = self.previous.start;
        let expr = self.and()?;
        if self.matches(&[Token::QuestionMark]) {
            let yes = self.statement()?;
            self.consume(Token::Colon, "Expected ':' after first part of condition.", &expr)?;
            let no = self.statement()?;
            return Ok(node(start, self.previous.end, Kind::Conditional, vec![expr, yes, no]));
        }
        Ok(expr)
    }
    fn and(&mut self) -> Res<Expr> {
        let mut expr = self.or()?;
        while self.matches(&[Token::And]) {
            let start = self.previous.start;
            let right = self.or()?;
            expr = node(start, self.previous.end, Kind::Logical(Token::And), vec![expr, right]);
        }
        Ok(expr)
    }
    fn or(&mut self) -> Res<Expr> {
        let mut expr = self.equality()?;
        while self.matches(&[Token::Or]) {
            let start = self.previous.start;
            let right = self.equality()?;
            expr = node(start, self.previous.end, Kind::Logical(Token::Or), vec![expr, right]);
        }
        Ok(expr)
    }
    fn binary(&mut self, tokens: &[Token], next: fn(&mut Self) -> Res<Expr>) -> Res<Expr> {
        let start = self.previous.start;
        let mut expr = next(self)?;
        while self.matches(tokens) {
            let op = self.previous.token;
            let right = next(self)?;
            expr = node(start, self.previous.end, Kind::Binary(op), vec![expr, right]);
        }
        Ok(expr)
    }
    fn equality(&mut self) -> Res<Expr> {
        self.binary(&[Token::EqualEqual, Token::BangEqual], Self::comparison)
    }
    fn comparison(&mut self) -> Res<Expr> {
        self.binary(&[Token::Greater, Token::GreaterEqual, Token::Less, Token::LessEqual], Self::term)
    }
    fn term(&mut self) -> Res<Expr> {
        self.binary(&[Token::Plus, Token::Minus], Self::factor)
    }
    fn factor(&mut self) -> Res<Expr> {
        self.binary(&[Token::Star, Token::Slash, Token::Percentage, Token::UpArrow], Self::bitwise)
    }
    fn bitwise(&mut self) -> Res<Expr> {
        use Token::*;
        self.binary(&[Ampersand, VBar, DoubleUpArrow, DoubleLess, DoubleGreater, TripleGreater], Self::unary)
    }
    fn unary(&mut self) -> Res<Expr> {
        if self.matches(&[Token::Bang, Token::Minus, Token::Tilde]) {
            let (start, op) = (self.previous.start, self.previous.token);
            let right = self.unary()?;
            return Ok(node(start, self.previous.end, Kind::Unary(op), vec![right]));
        }
        self.call()
    }
    fn call(&mut self) -> Res<Expr> {
        let mut expr = self.primary()?;
        let start = self.previous.start;
        loop {
            if self.matches(&[Token::LeftParen]) {
                expr = self.finish_call(expr)?;
            } else if self.matches(&[Token::Dot]) {
                if !self.check(Token::Identifier) {
                    expr = node(start, self.current.end, Kind::Get(String::new()), vec![expr]);
                }
                let name = self.consume(Token::Identifier, "Expected field name after '.'.", &expr)?;
                expr = node(start, self.previous.end, Kind::Get(name), vec![expr]);
            } else {
                return Ok(expr);
            }
        }
    }
    fn finish_call(&mut self, callee: Expr) -> Res<Expr> {
        let start = callee.start;
        let mut parts = vec![callee];
        if !self.check(Token::RightParen) {
            loop {
                parts.push(self.expression()?);
                if !self.matches(&[Token::Comma]) {
                    break;
                }
            }
        }
        let expr = node(start, self.previous.end, Kind::Call, parts);
        self.consume(Token::RightParen, "Expected ')' after function arguments.", &expr)?;
        Ok(expr)
    }
    fn primary(&mut self) -> Res<Expr> {
        let literals = [Token::Null, Token::String, Token::True, Token::False, Token::Number, Token::Identifier];
        if self.matches(&literals) {
            let p = &self.previous;
            let kind = match p.token {
                Token::Null => Kind::Null,
                Token::String => Kind::String(p.lexeme.clone()),
                Token::Number => Kind::Number(p.lexeme.parse().unwrap_or(0.0)),
                Token::Identifier => Kind::Variable(p.lexeme.clone()),
                t => Kind::Bool(t == Token::True),
            };
            return Ok(node(p.start, p.end, kind, Vec::new()));
        }
        if self.matches(&[Token::LeftParen]) {
            let start = self.previous.start;
            let inner = self.statement()?;
            let expr = node(start, self.previous.end, Kind::Group, vec![inner]);
            self.consume(Token::RightParen, "Expected ')' after expression.", &expr)?;
            return Ok(expr);
        }
        if self.matches(&[Token::LeftBrace]) {
            let (start, depth) = (self.previous.start, self.depth);
            self.depth += 1;
            let mut expr = match self.statement() {
                Ok(e) => e,
                Err(mut e) => {
                    e.expr.get_or_insert_with(|| node(start, self.previous.end, Kind::Block, Vec::new()));
                    return Err(e);
                }
            };
            if depth == 0 {
                expr = node(start, self.previous.end, Kind::Block, vec![expr]);
            }
            self.consume(Token::RightBrace, "Expected '}' after expression.", &expr)?;
            self.depth -= 1;
            return Ok(expr);
        }
        Err(self.error("Expected expression.", None))
    }
    fn synchronize(&mut self) {
        while !self.at_end() {
            if self.matches(&[Token::LeftBrace]) {
                self.depth += 1;
            } else if self.matches(&[Token::RightBrace]) {
                self.depth -= 1;
                if self.depth == 0 {
                    return;
                }
            } else {
                self.advance();
            }
        }
    }
    fn error(&self, message: &str, expr: Option<Expr>) -> Error {
        let c = &self.current;
        Error { line: c.line, character: c.character, ch: c.ch, message: message.to_owned(), expr }
    }
    /// The consumed token's text.
    fn consume(&mut self, token: Token, message: &str, expr: &Expr) -> Res<String> {
        if self.check(token) {
            self.advance();
            return Ok(self.previous.lexeme.clone());
        }
        Err(self.error(message, Some(expr.clone())))
    }
    fn matches(&mut self, tokens: &[Token]) -> bool {
        let hit = tokens.iter().any(|&t| self.check(t));
        if hit {
            self.advance();
        }
        hit
    }
    fn check(&self, token: Token) -> bool {
        !self.at_end() && self.current.token == token
    }
    fn advance(&mut self) {
        self.lexer.next();
        let l = &self.lexer;
        let next = Data {
            token: l.token,
            lexeme: l.lexeme.clone(),
            start: l.start,
            end: l.current,
            line: l.line,
            character: l.character,
            ch: l.ch,
        };
        self.previous = std::mem::replace(&mut self.current, next);
    }
    fn at_end(&self) -> bool {
        self.current.token == Token::Eof
    }
}

/// Which kind of value the block being compiled appends straight to the output.
#[derive(Default)]
struct Compiler {
    script: Script,
    block_depth: i32,
    constant_append: bool,
    variable_append: bool,
    get_append: bool,
    call_append: bool,
}

pub fn compile(parsed: &Parsed) -> Script {
    let mut c = Compiler::default();
    for e in &parsed.exprs {
        c.compile(e);
    }
    c.script
}

impl Compiler {
    fn constant(&mut self, v: Value) -> u8 {
        let known = self.script.constants.iter().position(|c| *c == v);
        // the index is one byte in the Java bytecode
        known.unwrap_or_else(|| {
            self.script.constants.push(v);
            self.script.constants.len() - 1
        }) as u8
    }
    fn write(&mut self, op: Op) {
        self.script.code.push(op);
    }
    fn patch(&mut self, at: usize) {
        let to = self.script.code.len();
        if let Op::Jump(j) | Op::JumpIfTrue(j) | Op::JumpIfFalse(j) = &mut self.script.code[at] {
            *j = to;
        }
    }
    fn jump(&mut self, op: fn(usize) -> Op) -> usize {
        self.write(op(0));
        self.script.code.len() - 1
    }
    fn compile(&mut self, expr: &Expr) {
        let c = &expr.children;
        match &expr.kind {
            Kind::Null => self.write(Op::Null),
            Kind::String(s) => {
                let i = self.constant(Value::string(s.as_str()));
                let append = self.block_depth == 0 || self.constant_append;
                self.write(if append { Op::ConstantAppend(i) } else { Op::Constant(i) });
            }
            Kind::Number(n) => {
                let i = self.constant(Value::Number(*n));
                self.write(Op::Constant(i));
            }
            Kind::Bool(b) => self.write(if *b { Op::True } else { Op::False }),
            Kind::Block => self.block(c.first()),
            Kind::Group => self.compile(&c[0]),
            Kind::Binary(op) => self.binary(*op, &c[0], &c[1]),
            Kind::Unary(op) => {
                self.compile(&c[0]);
                self.write(match op {
                    Token::Bang => Op::Not,
                    Token::Minus => Op::Negate,
                    _ => Op::BitwiseNot,
                });
            }
            Kind::Variable(name) => {
                let i = self.constant(Value::string(name.as_str()));
                self.write(if self.variable_append { Op::VariableAppend(i) } else { Op::Variable(i) });
            }
            Kind::Get(name) => {
                let append = std::mem::replace(&mut self.get_append, false);
                if let Kind::Variable(var) = &c[0].kind {
                    self.get_append = append;
                    let (a, b) = (self.constant(Value::string(var.as_str())), self.constant(Value::string(name.as_str())));
                    self.write(if append { Op::VariableGetAppend(a, b) } else { Op::VariableGet(a, b) });
                } else {
                    self.compile(&c[0]);
                    self.get_append = append;
                    let i = self.constant(Value::string(name.as_str()));
                    self.write(if append { Op::GetAppend(i) } else { Op::Get(i) });
                }
            }
            Kind::Call => {
                let append = self.call_append;
                self.compile(&c[0]);
                self.call_append = false;
                for arg in &c[1..] {
                    self.compile(arg);
                }
                self.call_append = append;
                let n = c.len() - 1;
                self.write(if append { Op::CallAppend(n) } else { Op::Call(n) });
            }
            Kind::Logical(op) => {
                self.compile(&c[0]);
                let end = self.jump(if *op == Token::And { Op::JumpIfFalse } else { Op::JumpIfTrue });
                self.write(Op::Pop);
                self.compile(&c[1]);
                self.patch(end);
            }
            Kind::Conditional => {
                self.compile(&c[0]);
                let no = self.jump(Op::JumpIfFalse);
                self.write(Op::Pop);
                self.compile(&c[1]);
                let end = self.jump(Op::Jump);
                self.patch(no);
                self.write(Op::Pop);
                self.compile(&c[2]);
                self.patch(end);
            }
            Kind::Section(index) => {
                self.write(Op::Section(*index as i8 as i32));
                self.compile(&c[0]);
            }
        }
    }
    fn block(&mut self, inner: Option<&Expr>) {
        self.block_depth += 1;
        match inner.map(|e| &e.kind) {
            Some(Kind::String(_)) => self.constant_append = true,
            Some(Kind::Variable(_)) => self.variable_append = true,
            Some(Kind::Get(_)) => self.get_append = true,
            Some(Kind::Call) => self.call_append = true,
            _ => {}
        }
        if let Some(e) = inner {
            self.compile(e);
        }
        if !self.constant_append && !self.variable_append && !self.get_append && !self.call_append {
            self.write(Op::Append);
        } else {
            (self.constant_append, self.variable_append) = (false, false);
            (self.get_append, self.call_append) = (false, false);
        }
        self.block_depth -= 1;
    }
    fn binary(&mut self, op: Token, left: &Expr, right: &Expr) {
        self.compile(left);
        if op == Token::Plus {
            let constant = match &right.kind {
                Kind::String(s) => Some(Value::string(s.as_str())),
                Kind::Number(n) => Some(Value::Number(*n)),
                _ => None,
            };
            if let Some(v) = constant {
                let i = self.constant(v);
                return self.write(Op::AddConstant(i));
            }
        }
        self.compile(right);
        self.write(match op {
            Token::Plus => Op::Add,
            Token::Minus => Op::Subtract,
            Token::Star => Op::Multiply,
            Token::Slash => Op::Divide,
            Token::Percentage => Op::Modulo,
            Token::UpArrow => Op::Power,
            Token::EqualEqual => Op::Equals,
            Token::BangEqual => Op::NotEquals,
            Token::Greater => Op::Greater,
            Token::GreaterEqual => Op::GreaterEqual,
            Token::Less => Op::Less,
            Token::LessEqual => Op::LessEqual,
            Token::Ampersand => Op::BitwiseAnd,
            Token::VBar => Op::BitwiseOr,
            Token::DoubleUpArrow => Op::BitwiseXor,
            Token::DoubleLess => Op::LeftShift,
            Token::DoubleGreater => Op::RightShift,
            _ => Op::UnsignedRightShift,
        });
    }
}

/// `SemanticTokenType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Semantic {
    Dot,
    Comma,
    Operator,
    String,
    Number,
    Keyword,
    Paren,
    Brace,
    Identifier,
    Map,
    Section,
    Error,
}

/// `SemanticTokenProvider.get`: (type, start, end) in characters, by start.
pub fn semantic_tokens(source: &str) -> Vec<(Semantic, usize, usize)> {
    use Token::*;
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut lexer = Lexer::new(&chars);
    lexer.next();
    while lexer.token != Eof {
        let kind = match lexer.token {
            Dot => Some(Semantic::Dot),
            Comma => Some(Semantic::Comma),
            EqualEqual | BangEqual | Greater | GreaterEqual | Less | LessEqual | Plus | Minus | Star | Slash | Percentage
            | UpArrow | Bang | QuestionMark | Colon | Ampersand | VBar | DoubleUpArrow | DoubleLess | DoubleGreater
            | TripleGreater | Tilde => Some(Semantic::Operator),
            String => lexer.in_expression().then_some(Semantic::String),
            Number => Some(Semantic::Number),
            Null | True | False | And | Or => Some(Semantic::Keyword),
            LeftParen | RightParen => Some(Semantic::Paren),
            LeftBrace | RightBrace => Some(Semantic::Brace),
            Section => Some(Semantic::Section),
            Identifier | Error | Eof => None,
        };
        if let Some(k) = kind {
            tokens.push((k, lexer.start, lexer.current));
        }
        lexer.next();
    }
    let parsed = parse(source);
    if let Some(e) = parsed.errors.first() {
        tokens.retain(|t| t.2 as i64 <= e.character as i64);
        tokens.push((Semantic::Error, e.character.max(0) as usize, chars.len()));
    } else {
        for e in &parsed.exprs {
            visit(e, false, &mut tokens);
        }
    }
    tokens.sort_by_key(|t| t.1);
    tokens
}

fn visit(e: &Expr, in_get: bool, tokens: &mut Vec<(Semantic, usize, usize)>) {
    match &e.kind {
        Kind::Variable(name) if !in_get => tokens.push((Semantic::Identifier, e.end - name.chars().count(), e.end)),
        Kind::Get(name) => {
            let object = &e.children[0];
            match &object.kind {
                Kind::Variable(_) => tokens.push((Semantic::Map, object.start, object.end)),
                Kind::Get(inner) => tokens.push((Semantic::Map, object.end - inner.chars().count(), object.end)),
                _ => {}
            }
            if !in_get {
                tokens.push((Semantic::Identifier, e.end - name.chars().count(), e.end));
            }
        }
        _ => {}
    }
    let get = matches!(e.kind, Kind::Get(_));
    for c in &e.children {
        visit(c, get, tokens);
    }
}
