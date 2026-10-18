//! The organization chart as a tree: who reports to whom, read from the
//! members' `reports_to`.
use super::model::{Company, Member};

/// A member whose `reports_to` chain loops back, if any. A chain that
/// leaves the company ends; `validate` reports unknown managers.
pub(crate) fn cycle(company: &Company) -> Option<&str> {
    company.agents.iter().find_map(|start| {
        let mut current = start;
        // A chain longer than the member count must repeat someone.
        for _ in 0..company.agents.len() {
            let manager = current.reports_to.as_deref()?;
            current = company.member(manager)?;
            if current.id == start.id {
                return Some(start.id.as_str());
            }
        }
        None
    })
}

/// Members nobody in the company manages, in file order.
pub(crate) fn roots(company: &Company) -> impl Iterator<Item = &Member> {
    company.agents.iter().filter(|member| {
        member
            .reports_to
            .as_deref()
            .is_none_or(|manager| company.member(manager).is_none())
    })
}

/// The members reporting directly to `id`, in file order.
pub(crate) fn reports<'a>(company: &'a Company, id: &'a str) -> impl Iterator<Item = &'a Member> {
    company
        .agents
        .iter()
        .filter(move |member| member.reports_to.as_deref() == Some(id))
}

/// Every member once, depth first from the roots, with its depth: the
/// order an indented chart draws. Members a cycle cuts off from every root
/// (only in unchecked data) are left out.
pub(crate) fn rows(company: &Company) -> Vec<(usize, &Member)> {
    let mut rows = Vec::with_capacity(company.agents.len());
    let mut stack: Vec<(usize, &Member)> = roots(company).map(|member| (0, member)).collect();
    stack.reverse();
    while let Some((depth, member)) = stack.pop() {
        if rows.len() >= company.agents.len() {
            break;
        }
        rows.push((depth, member));
        let mut children: Vec<_> = reports(company, &member.id)
            .map(|child| (depth + 1, child))
            .collect();
        children.reverse();
        stack.extend(children);
    }
    rows
}
