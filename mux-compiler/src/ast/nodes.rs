mod cleanup;

use crate::lexer::Span;

use super::Spanned;
use super::literals::{EnumVariant, Field, LiteralNode, Param, TraitBound, TraitRef, WhereClause};
use super::operators::BinaryOp;
use super::operators::UnaryOp;
use super::patterns::MatchArm;
use super::types::TypeNode;

#[derive(Debug, Clone, PartialEq)]
pub enum AstNode {
    Function(FunctionNode),
    Class {
        name: String,
        type_params: Vec<(String, Vec<TraitBound>)>,
        traits: Vec<TraitRef>,
        fields: Vec<Field>,
        methods: Vec<FunctionNode>,
        where_clause: Option<WhereClause>,
        span: Span,
    },
    Interface {
        name: String,
        type_params: Vec<(String, Vec<TraitBound>)>,
        fields: Vec<Field>,
        methods: Vec<FunctionNode>,
        span: Span,
    },
    Enum {
        name: String,
        type_params: Vec<(String, Vec<TraitBound>)>,
        variants: Vec<EnumVariant>,
        span: Span,
    },
    /// A named test block. Test blocks are parsed as declarations so normal
    /// builds can omit them; the `mux test` command discovers and executes
    /// them in isolated processes.
    Test {
        name: String,
        body: Vec<StatementNode>,
        span: Span,
    },
    Statement(StatementNode),
}

impl Spanned for AstNode {
    fn span(&self) -> &Span {
        match self {
            AstNode::Function(func) => &func.span,
            AstNode::Class { span, .. }
            | AstNode::Interface { span, .. }
            | AstNode::Enum { span, .. }
            | AstNode::Test { span, .. } => span,
            AstNode::Statement(stmt) => stmt.span(),
        }
    }
}

impl AstNode {
    // note, we only convert statement and function variants to statements.
    // class, interface, and enum are top-level declarations in the language
    // and cannot appear as statements, they must be handled separately.
    #[must_use]
    pub fn into_statement(self) -> Option<StatementNode> {
        match self {
            AstNode::Statement(stmt) => Some(stmt),
            AstNode::Function(func) => {
                let span = func.span;
                Some(StatementNode {
                    kind: StatementKind::Function(func),
                    span,
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImportSpec {
    // import logger (as alias)
    Module {
        alias: Option<String>,
    },
    // import logger.log (as alias)
    Item {
        item: String,
        alias: Option<String>,
    },
    // import logger.(log, error, warn as w)
    Items {
        items: Vec<(String, Option<String>)>,
    },
    // import logger.*
    Wildcard,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    AutoDecl(String, TypeNode, ExpressionNode),
    TypedDecl(String, TypeNode, ExpressionNode),
    /// `Type name` with no initializer.
    ///
    /// Mux has no exceptions and no propagation operator, so a fallible call is
    /// opened with `match`. Keeping that flat needs somewhere to bind the value
    /// before the match, and for a class type there is no zero value to
    /// initialize with - so `TcpStream stream` had to be writable before
    /// `accept()` could be consumed outside its arm (issue #393).
    ///
    /// Reading one before it is assigned is a compile error, so this does not
    /// introduce uninitialized values; it only separates declaring from
    /// assigning.
    UninitDecl(String, TypeNode),
    ConstDecl(String, TypeNode, ExpressionNode),
    Function(FunctionNode),
    Import {
        module_path: String,
        spec: ImportSpec,
    },
    Return(Option<ExpressionNode>),
    If {
        cond: ExpressionNode,
        then_block: Vec<StatementNode>,
        else_block: Option<Vec<StatementNode>>,
    },
    While {
        cond: ExpressionNode,
        body: Vec<StatementNode>,
    },
    For {
        var: String,
        var_type: TypeNode,
        iter: ExpressionNode,
        body: Vec<StatementNode>,
    },
    Match {
        expr: ExpressionNode,
        arms: Vec<MatchArm>,
    },
    Break,
    Continue,
    Expression(ExpressionNode),
    Block(Vec<StatementNode>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatementNode {
    pub kind: StatementKind,
    pub span: Span,
}

impl StatementNode {
    #[must_use]
    pub fn into_kind(mut self) -> StatementKind {
        self.take_kind()
    }

    pub(crate) fn into_block_or_single(mut self) -> Vec<Self> {
        if let StatementKind::Block(body) = &mut self.kind {
            return std::mem::take(body);
        }
        vec![self]
    }

    fn take_kind(&mut self) -> StatementKind {
        std::mem::replace(&mut self.kind, StatementKind::Break)
    }
}

impl Spanned for StatementNode {
    fn span(&self) -> &Span {
        &self.span
    }
}

impl From<ExpressionNode> for StatementNode {
    fn from(expr: ExpressionNode) -> Self {
        StatementNode {
            kind: StatementKind::Expression(expr),
            span: Span::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Literal(LiteralNode),
    None,
    Identifier(String),
    Binary {
        left: Box<ExpressionNode>,
        op: BinaryOp,
        op_span: Span,
        right: Box<ExpressionNode>,
    },
    Unary {
        op: UnaryOp,
        op_span: Span,
        expr: UnaryOperand,
        postfix: bool,
    },
    Call {
        func: Box<ExpressionNode>,
        args: Vec<ExpressionNode>,
    },
    FieldAccess {
        expr: Box<ExpressionNode>,
        field: String,
    },
    ListAccess {
        expr: Box<ExpressionNode>,
        index: Box<ExpressionNode>,
    },
    /// `xs[a:b]`, half-open. Either bound may be omitted (`xs[:b]`, `xs[a:]`,
    /// `xs[:]`), which is why they are optional rather than defaulted here -
    /// the default for `end` is the length, which the parser does not know.
    Slice {
        expr: Box<ExpressionNode>,
        start: Option<Box<ExpressionNode>>,
        end: Option<Box<ExpressionNode>>,
    },
    ListLiteral(Vec<ExpressionNode>),
    MapLiteral {
        key_type: Box<TypeNode>,
        value_type: Box<TypeNode>,
        entries: Vec<(ExpressionNode, ExpressionNode)>,
    },
    SetLiteral(Vec<ExpressionNode>),
    TupleLiteral(Vec<ExpressionNode>),
    If {
        cond: Box<ExpressionNode>,
        then_expr: Box<ExpressionNode>,
        else_expr: Box<ExpressionNode>,
    },
    /// An expression-valued pattern match. Each arm uses the same pattern and
    /// braces as a statement match, but its final expression supplies the
    /// value; a `return` arm may diverge explicitly.
    Match {
        expr: Box<ExpressionNode>,
        arms: Vec<MatchArm>,
    },
    Lambda {
        params: Vec<Param>,
        return_type: TypeNode,
        body: Vec<StatementNode>,
        where_clause: Option<WhereClause>,
    },
    GenericType(String, Vec<TypeNode>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionNode {
    pub kind: ExpressionKind,
    pub span: Span,
}

impl ExpressionNode {
    #[must_use]
    pub fn into_kind(mut self) -> ExpressionKind {
        self.take_kind()
    }

    fn take_kind(&mut self) -> ExpressionKind {
        std::mem::replace(&mut self.kind, ExpressionKind::None)
    }
}

/// Owns a unary operand that the AST cleanup can take before dropping its node.
#[derive(Clone, PartialEq)]
pub struct UnaryOperand {
    inner: Box<ExpressionNode>,
    #[cfg(test)]
    drop_counter: Option<std::rc::Rc<std::cell::Cell<usize>>>,
}

impl std::fmt::Debug for UnaryOperand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(formatter)
    }
}

impl UnaryOperand {
    #[must_use]
    pub fn new(expr: ExpressionNode) -> Self {
        Self {
            inner: Box::new(expr),
            #[cfg(test)]
            drop_counter: None,
        }
    }
}

impl std::ops::Deref for UnaryOperand {
    type Target = ExpressionNode;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl AsRef<ExpressionNode> for UnaryOperand {
    fn as_ref(&self) -> &ExpressionNode {
        self
    }
}

#[cfg(test)]
impl Drop for UnaryOperand {
    fn drop(&mut self) {
        if let Some(counter) = &self.drop_counter {
            counter.set(counter.get() + 1);
        }
    }
}

impl Spanned for ExpressionNode {
    fn span(&self) -> &Span {
        &self.span
    }
}

impl From<LiteralNode> for ExpressionNode {
    fn from(lit: LiteralNode) -> Self {
        ExpressionNode {
            kind: ExpressionKind::Literal(lit),
            span: Span::default(),
        }
    }
}

impl From<&str> for ExpressionNode {
    fn from(ident: &str) -> Self {
        ExpressionNode {
            kind: ExpressionKind::Identifier(ident.to_string()),
            span: Span::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionNode {
    pub name: String,
    pub type_params: Vec<(String, Vec<TraitBound>)>,
    pub params: Vec<Param>,
    pub return_type: TypeNode,
    pub body: Vec<StatementNode>,
    pub span: Span,
    pub is_common: bool,
    pub where_clause: Option<WhereClause>,
}

#[cfg(test)]
mod tests {
    use super::{ExpressionKind, ExpressionNode, UnaryOperand};
    use crate::ast::{BinaryOp, UnaryOp};
    use crate::lexer::Span;
    use std::cell::Cell;
    use std::rc::Rc;

    fn prefix_chain(depth: usize, drops: &Rc<Cell<usize>>) -> ExpressionNode {
        let mut expression = ExpressionNode::from("value");
        for _ in 0..depth {
            let mut operand = UnaryOperand::new(expression);
            operand.drop_counter = Some(Rc::clone(drops));
            expression = ExpressionNode {
                kind: ExpressionKind::Unary {
                    op: UnaryOp::Not,
                    op_span: Span::default(),
                    expr: operand,
                    postfix: false,
                },
                span: Span::default(),
            };
        }
        expression
    }

    #[test]
    fn unary_operands_drop_once_in_chains_and_mixed_expressions() {
        let drops = Rc::new(Cell::new(0));
        drop(prefix_chain(64, &drops));
        assert_eq!(drops.get(), 64);

        let mixed = ExpressionNode {
            kind: ExpressionKind::Binary {
                left: Box::new(prefix_chain(3, &drops)),
                op: BinaryOp::LogicalAnd,
                op_span: Span::default(),
                right: Box::new(prefix_chain(5, &drops)),
            },
            span: Span::default(),
        };
        drop(mixed);
        assert_eq!(drops.get(), 72);
    }

    #[test]
    fn unary_operand_debug_preserves_expression_representation() {
        let expression = ExpressionNode::from("value");
        let operand = UnaryOperand::new(expression.clone());
        assert_eq!(format!("{operand:?}"), format!("{expression:?}"));
        assert_eq!(format!("{operand:#?}"), format!("{expression:#?}"));
    }

    #[test]
    fn drops_mixed_expressions_across_statement_bodies() {
        use super::{MatchArm, Param, StatementKind, StatementNode, WhereClause};
        use crate::ast::{PatternNode, PrimitiveType};

        const LAYERS: usize = 8;
        let drops = Rc::new(Cell::new(0));
        let mut expression = ExpressionNode::from("value");

        for _ in 0..LAYERS {
            let binary = ExpressionNode {
                kind: ExpressionKind::Binary {
                    left: Box::new(prefix_chain(1, &drops)),
                    op: BinaryOp::LogicalAnd,
                    op_span: Span::default(),
                    right: Box::new(expression),
                },
                span: Span::default(),
            };
            expression = ExpressionNode {
                kind: ExpressionKind::Lambda {
                    params: vec![Param {
                        name: "value".to_string(),
                        name_span: Span::default(),
                        type_: PrimitiveType::Bool.into(),
                        default_value: Some(prefix_chain(1, &drops)),
                    }],
                    return_type: PrimitiveType::Bool.into(),
                    body: vec![StatementNode {
                        kind: StatementKind::Match {
                            expr: prefix_chain(1, &drops),
                            arms: vec![MatchArm {
                                pattern: PatternNode::Wildcard,
                                guard: Some(prefix_chain(1, &drops)),
                                body: vec![StatementNode {
                                    kind: StatementKind::Block(vec![StatementNode {
                                        kind: StatementKind::Return(Some(binary)),
                                        span: Span::default(),
                                    }]),
                                    span: Span::default(),
                                }],
                            }],
                        },
                        span: Span::default(),
                    }],
                    where_clause: Some(WhereClause {
                        predicates: vec![prefix_chain(1, &drops)],
                        span: Span::default(),
                    }),
                },
                span: Span::default(),
            };
        }

        drop(StatementNode::from(expression));
        assert_eq!(drops.get(), LAYERS * 5);
    }
}
