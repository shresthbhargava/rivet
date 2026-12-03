//! Every AST node must carry the span of exactly the source it came from.

use rivet_parser::*;

fn parse(source: &str) -> Program {
    parse_source(source).unwrap_or_else(|e| panic!("{source:?}: {e:?}"))
}

/// Collects `(kind, source text)` for every node, and checks on the way that
/// children lie inside their parent, in order and without overlapping.
struct Walker<'a> {
    source: &'a str,
    nodes: Vec<(&'static str, &'a str)>,
}

impl<'a> Walker<'a> {
    fn node(&mut self, kind: &'static str, span: Span, children: &[Span]) {
        let mut end = span.start;
        for child in children {
            assert!(child.start >= end, "{kind}: children overlap or escape");
            assert!(child.end <= span.end, "{kind}: child ends outside");
            end = child.end;
        }
        let text = &self.source[span.start..span.end];
        assert_eq!(text, text.trim(), "{kind}: span includes whitespace");
        self.nodes.push((kind, text));
    }

    fn statement(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(b) | StmtKind::Const(b) => {
                let mut children = vec![b.name.span];
                children.extend(b.ty.iter().map(|t| t.span));
                children.push(b.value.span);
                let kind = if matches!(s.kind, StmtKind::Let(_)) {
                    "let"
                } else {
                    "const"
                };
                self.node(kind, s.span, &children);
                self.node("name", b.name.span, &[]);
                if let Some(ty) = &b.ty {
                    self.node("type", ty.span, &[]);
                }
                self.expr(&b.value);
            }
            StmtKind::Print(e) => {
                self.node("print", s.span, &[e.span]);
                self.expr(e);
            }
            StmtKind::Assign(a) => {
                self.node("assign", s.span, &[a.target.span, a.value.span]);
                self.node("name", a.target.span, &[]);
                self.expr(&a.value);
            }
            StmtKind::While(w) => {
                self.node("while", s.span, &[w.condition.span, w.body.span]);
                self.expr(&w.condition);
                self.block(&w.body);
            }
            StmtKind::Break => self.node("break", s.span, &[]),
            StmtKind::Continue => self.node("continue", s.span, &[]),
            StmtKind::Fn(f) => {
                let mut children = vec![f.name.span];
                for p in &f.params {
                    children.extend([p.name.span, p.ty.span]);
                }
                children.extend(f.return_type.iter().map(|t| t.span));
                children.push(f.body.span);
                self.node("fn", s.span, &children);
                self.node("name", f.name.span, &[]);
                for p in &f.params {
                    self.node("name", p.name.span, &[]);
                    self.node("type", p.ty.span, &[]);
                }
                if let Some(ty) = &f.return_type {
                    self.node("type", ty.span, &[]);
                }
                self.block(&f.body);
            }
            StmtKind::Return(value) => {
                let children: Vec<Span> = value.iter().map(|e| e.span).collect();
                self.node("return", s.span, &children);
                if let Some(e) = value {
                    self.expr(e);
                }
            }
            StmtKind::Expr(e) => {
                assert_eq!(s.span, e.span);
                self.node("expr-stmt", s.span, &[e.span]);
                self.expr(e);
            }
            StmtKind::If(i) => {
                let mut children = vec![i.condition.span, i.then_block.span];
                children.extend(i.else_block.iter().map(|b| b.span));
                self.node("if", s.span, &children);
                self.expr(&i.condition);
                self.block(&i.then_block);
                if let Some(block) = &i.else_block {
                    self.block(block);
                }
            }
        }
    }

    fn block(&mut self, b: &Block) {
        let children: Vec<Span> = b.statements.iter().map(|s| s.span).collect();
        self.node("block", b.span, &children);
        b.statements.iter().for_each(|s| self.statement(s));
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int(_) => self.node("int", e.span, &[]),
            ExprKind::String(_) => self.node("string", e.span, &[]),
            ExprKind::Bool(_) => self.node("bool", e.span, &[]),
            ExprKind::Name(_) => self.node("var", e.span, &[]),
            ExprKind::Call { callee, args } => {
                let mut children = vec![callee.span];
                children.extend(args.iter().map(|a| a.span));
                self.node("call", e.span, &children);
                self.node("callee", callee.span, &[]);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Binary { left, op, right } => {
                self.node("binary", e.span, &[left.span, op.span, right.span]);
                self.expr(left);
                self.node("op", op.span, &[]);
                self.expr(right);
            }
            ExprKind::Member { object, field } => {
                self.node("member", e.span, &[object.span, field.span]);
                self.expr(object);
                self.node("field", field.span, &[]);
            }
            ExprKind::Negate(inner) => {
                self.node("negate", e.span, &[inner.span]);
                self.expr(inner);
            }
            ExprKind::Paren(inner) => {
                self.node("paren", e.span, &[inner.span]);
                self.expr(inner);
            }
        }
    }
}

fn nodes(source: &str) -> Vec<(&'static str, &str)> {
    let program = parse(source);
    assert_eq!(program.span, Span::new(0, source.len()));
    let mut walker = Walker {
        source,
        nodes: Vec::new(),
    };
    program.statements.iter().for_each(|s| walker.statement(s));
    walker.nodes
}

#[test]
fn bindings_and_expressions() {
    assert_eq!(
        nodes("let total: i64 = (a.b + 2) * 3  # note\n"),
        [
            ("let", "let total: i64 = (a.b + 2) * 3"),
            ("name", "total"),
            ("type", "i64"),
            ("binary", "(a.b + 2) * 3"),
            ("paren", "(a.b + 2)"),
            ("binary", "a.b + 2"),
            ("member", "a.b"),
            ("var", "a"),
            ("field", "b"),
            ("op", "+"),
            ("int", "2"),
            ("op", "*"),
            ("int", "3"),
        ]
    );
}

#[test]
fn nested_blocks_and_every_statement_kind() {
    let source = "if x >= 1 {\n  const s = \"hi\"\n  print true\n}\nelse {\n  if y { f }\n}";
    assert_eq!(
        nodes(source),
        [
            ("if", source),
            ("binary", "x >= 1"),
            ("var", "x"),
            ("op", ">="),
            ("int", "1"),
            ("block", "{\n  const s = \"hi\"\n  print true\n}"),
            ("const", "const s = \"hi\""),
            ("name", "s"),
            ("string", "\"hi\""),
            ("print", "print true"),
            ("bool", "true"),
            ("block", "{\n  if y { f }\n}"),
            ("if", "if y { f }"),
            ("var", "y"),
            ("block", "{ f }"),
            ("expr-stmt", "f"),
            ("var", "f"),
        ]
    );
}

#[test]
fn unicode_bom_and_crlf() {
    let source = "\u{feff}let café = \"日本𝑥\"\r\nprint ( café\r\n + π.ñ )\r\n";
    assert_eq!(
        nodes(source),
        [
            ("let", "let café = \"日本𝑥\""),
            ("name", "café"),
            ("string", "\"日本𝑥\""),
            ("print", "print ( café\r\n + π.ñ )"),
            ("paren", "( café\r\n + π.ñ )"),
            ("binary", "café\r\n + π.ñ"),
            ("var", "café"),
            ("op", "+"),
            ("member", "π.ñ"),
            ("var", "π"),
            ("field", "ñ"),
        ]
    );
}

#[test]
fn empty_blocks_and_programs() {
    assert_eq!(nodes(""), []);
    assert_eq!(nodes("  # only a comment\n"), []);
    assert_eq!(
        nodes("if a {}"),
        [("if", "if a {}"), ("var", "a"), ("block", "{}")]
    );
}

#[test]
fn functions_returns_and_calls() {
    let source = "fn f(a: i32) -> i64 {\n  return g(a, 2)\n}\nfn h() { return }";
    assert_eq!(
        nodes(source),
        [
            ("fn", "fn f(a: i32) -> i64 {\n  return g(a, 2)\n}"),
            ("name", "f"),
            ("name", "a"),
            ("type", "i32"),
            ("type", "i64"),
            ("block", "{\n  return g(a, 2)\n}"),
            ("return", "return g(a, 2)"),
            ("call", "g(a, 2)"),
            ("callee", "g"),
            ("var", "a"),
            ("int", "2"),
            ("fn", "fn h() { return }"),
            ("name", "h"),
            ("block", "{ return }"),
            ("return", "return"),
        ]
    );
}

#[test]
fn loops_and_assignment() {
    let source = "let mut i = 0\nwhile i < 2 {\n  i = i + 1\n  continue\n  break\n}";
    assert_eq!(
        nodes(source),
        [
            ("let", "let mut i = 0"),
            ("name", "i"),
            ("int", "0"),
            (
                "while",
                "while i < 2 {\n  i = i + 1\n  continue\n  break\n}"
            ),
            ("binary", "i < 2"),
            ("var", "i"),
            ("op", "<"),
            ("int", "2"),
            ("block", "{\n  i = i + 1\n  continue\n  break\n}"),
            ("assign", "i = i + 1"),
            ("name", "i"),
            ("binary", "i + 1"),
            ("var", "i"),
            ("op", "+"),
            ("int", "1"),
            ("continue", "continue"),
            ("break", "break"),
        ]
    );
}
