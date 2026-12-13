use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Display;
use std::hash::Hash;

/// Relative position for agent-friendly move operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovePosition<T> {
    Top,
    Bottom,
    Before(T),
    After(T),
}

/// Resolve a priority-prefix `patch` against an `inherited` canonical list.
///
/// Rules:
/// - Items listed in `patch` come first (deduplicated; unknown/deleted IDs ignored).
/// - All remaining items from `inherited` follow in their inherited order.
/// - Omitting an ID from `patch` can NEVER hide or drop it.
pub fn resolve_order<T>(inherited: &[T], patch: Option<&[T]>) -> Vec<T>
where
    T: Clone + Eq + Hash,
{
    let Some(prefix) = patch else {
        return inherited.to_vec();
    };

    let valid: HashSet<&T> = inherited.iter().collect();
    let mut seen: HashSet<&T> = HashSet::with_capacity(inherited.len());
    let mut result = Vec::with_capacity(inherited.len());

    for id in prefix {
        if valid.contains(id) && seen.insert(id) {
            result.push(id.clone());
        }
    }
    for id in inherited {
        if seen.insert(id) {
            result.push(id.clone());
        }
    }
    result
}

/// Compute the shortest priority prefix `P` such that `resolve_order(inherited, Some(&P)) == target`.
///
/// Returns `None` when `target == inherited` (meaning the override should be dropped).
///
/// Example:
/// - `inherited = [A, B, C, D]`, `target = [C, A, B, D]` -> `Some([C])`
/// - `inherited = [A, B, C, D]`, `target = [A, D, B, C]` -> `Some([A, D])`
/// - `inherited = [A, B, C, D]`, `target = [A, B, C, D]` -> `None`
pub fn compact_order<T>(inherited: &[T], target: &[T]) -> Option<Vec<T>>
where
    T: Clone + Eq + Hash,
{
    if inherited == target {
        return None;
    }

    // Try shortest prefix length 0..=target.len().
    // Because lists are small (sections ~5-10, items ~5-30), exact search is sub-microsecond.
    for len in 0..=target.len() {
        let candidate = &target[..len];
        if resolve_order(inherited, Some(candidate)) == target {
            return if len == 0 {
                None
            } else {
                Some(candidate.to_vec())
            };
        }
    }

    Some(target.to_vec())
}

/// Apply a relative move to an ordered list, returning the new list.
pub fn apply_move<T>(current: &[T], id: &T, position: &MovePosition<T>) -> Result<Vec<T>, CoreError>
where
    T: Clone + Eq + Display,
{
    let src_idx = current
        .iter()
        .position(|x| x == id)
        .ok_or_else(|| CoreError::ItemNotFound(id.to_string()))?;

    let mut next = current.to_vec();
    let item = next.remove(src_idx);

    match position {
        MovePosition::Top => next.insert(0, item),
        MovePosition::Bottom => next.push(item),
        MovePosition::Before(anchor) => {
            if anchor == id {
                next.insert(src_idx, item);
            } else {
                let idx = next
                    .iter()
                    .position(|x| x == anchor)
                    .ok_or_else(|| CoreError::MoveAnchorNotFound(anchor.to_string()))?;
                next.insert(idx, item);
            }
        }
        MovePosition::After(anchor) => {
            if anchor == id {
                next.insert(src_idx, item);
            } else {
                let idx = next
                    .iter()
                    .position(|x| x == anchor)
                    .ok_or_else(|| CoreError::MoveAnchorNotFound(anchor.to_string()))?;
                next.insert(idx + 1, item);
            }
        }
    }

    Ok(next)
}
