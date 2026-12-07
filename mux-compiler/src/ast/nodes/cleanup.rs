//! Drain owned expression and statement children before their nodes are dropped.

use super::{
    ExpressionKind, ExpressionNode, FunctionNode, MatchArm, Param, StatementKind, StatementNode,
    WhereClause,
};

enum Pending {
    Expression(ExpressionNode),
    Statement(StatementNode),
}

#[derive(Default)]
struct WorkList(Vec<Pending>);

impl Drop for ExpressionNode {
    fn drop(&mut self) {
        if matches!(
            self.kind,
            ExpressionKind::None
                | ExpressionKind::Literal(_)
                | ExpressionKind::Identifier(_)
                | ExpressionKind::GenericType(..)
        ) {
            return;
        }
        let mut work = WorkList::default();
        work.expression_children(self.take_kind());
        work.drain();
    }
}

impl Drop for StatementNode {
    fn drop(&mut self) {
        if matches!(
            self.kind,
            StatementKind::Break
                | StatementKind::Continue
                | StatementKind::Import { .. }
                | StatementKind::UninitDecl(..)
        ) {
            return;
        }
        let mut work = WorkList::default();
        work.statement_children(self.take_kind());
        work.drain();
    }
}

impl WorkList {
    fn drain(&mut self) {
        while let Some(node) = self.0.pop() {
            // Taking the kind leaves a leaf behind, so dropping the emptied
            // node does not enter the work list again.
            match node {
                Pending::Expression(mut node) => self.expression_children(node.take_kind()),
                Pending::Statement(mut node) => self.statement_children(node.take_kind()),
            }
        }
    }

    fn expression(&mut self, node: ExpressionNode) {
        self.0.push(Pending::Expression(node));
    }

    fn expressions(&mut self, nodes: impl IntoIterator<Item = ExpressionNode>) {
        self.0.extend(nodes.into_iter().map(Pending::Expression));
    }

    fn statements(&mut self, body: Vec<StatementNode>) {
        self.0.extend(body.into_iter().map(Pending::Statement));
    }

    fn signature(&mut self, params: Vec<Param>, where_clause: Option<WhereClause>) {
        for Param {
            name: _,
            name_span: _,
            type_: _,
            default_value,
        } in params
        {
            self.expressions(default_value);
        }
        if let Some(WhereClause {
            predicates,
            span: _,
        }) = where_clause
        {
            self.expressions(predicates);
        }
    }

    fn arms(&mut self, arms: Vec<MatchArm>) {
        for MatchArm {
            pattern: _,
            guard,
            body,
        } in arms
        {
            self.expressions(guard);
            self.statements(body);
        }
    }

    fn expression_children(&mut self, kind: ExpressionKind) {
        match kind {
            ExpressionKind::Literal(_)
            | ExpressionKind::None
            | ExpressionKind::Identifier(_)
            | ExpressionKind::GenericType(..) => {}
            ExpressionKind::Binary {
                left,
                op: _,
                op_span: _,
                right,
            } => self.expressions([*left, *right]),
            ExpressionKind::Unary {
                op: _,
                op_span: _,
                mut expr,
                postfix: _,
            } => self.expression(std::mem::replace(
                expr.inner.as_mut(),
                ExpressionNode {
                    kind: ExpressionKind::None,
                    span: Default::default(),
                },
            )),
            ExpressionKind::Call { func, args } => {
                self.expression(*func);
                self.expressions(args);
            }
            ExpressionKind::FieldAccess { expr, field: _ } => self.expression(*expr),
            ExpressionKind::ListAccess { expr, index } => self.expressions([*expr, *index]),
            ExpressionKind::Slice { expr, start, end } => {
                self.expression(*expr);
                self.expressions(start.into_iter().chain(end).map(|node| *node));
            }
            ExpressionKind::ListLiteral(items)
            | ExpressionKind::SetLiteral(items)
            | ExpressionKind::TupleLiteral(items) => self.expressions(items),
            ExpressionKind::MapLiteral {
                key_type: _,
                value_type: _,
                entries,
            } => self.expressions(entries.into_iter().flat_map(|(key, value)| [key, value])),
            ExpressionKind::If {
                cond,
                then_expr,
                else_expr,
            } => self.expressions([*cond, *then_expr, *else_expr]),
            ExpressionKind::Match { expr, arms } => {
                self.expression(*expr);
                self.arms(arms);
            }
            ExpressionKind::Lambda {
                params,
                return_type: _,
                body,
                where_clause,
            } => {
                self.signature(params, where_clause);
                self.statements(body);
            }
        }
    }

    fn statement_children(&mut self, kind: StatementKind) {
        match kind {
            StatementKind::UninitDecl(..)
            | StatementKind::Import { .. }
            | StatementKind::Break
            | StatementKind::Continue => {}
            StatementKind::AutoDecl(_, _, expr)
            | StatementKind::TypedDecl(_, _, expr)
            | StatementKind::ConstDecl(_, _, expr)
            | StatementKind::Expression(expr) => self.expression(expr),
            StatementKind::Function(FunctionNode {
                name: _,
                type_params: _,
                params,
                return_type: _,
                body,
                span: _,
                is_common: _,
                where_clause,
            }) => {
                self.signature(params, where_clause);
                self.statements(body);
            }
            StatementKind::Return(expr) => self.expressions(expr),
            StatementKind::If {
                cond,
                then_block,
                else_block,
            } => {
                self.expression(cond);
                self.statements(then_block);
                if let Some(body) = else_block {
                    self.statements(body);
                }
            }
            StatementKind::While { cond, body }
            | StatementKind::For {
                var: _,
                var_type: _,
                iter: cond,
                body,
            } => {
                self.expression(cond);
                self.statements(body);
            }
            StatementKind::Match { expr, arms } => {
                self.expression(expr);
                self.arms(arms);
            }
            StatementKind::Block(body) => self.statements(body),
        }
    }
}
