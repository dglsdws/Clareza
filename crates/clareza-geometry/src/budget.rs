//! Limits on how much a file can multiply itself. In IFC a shape can be a copy
//! of copies and a cut can reuse other cuts, so a few lines can describe more
//! geometry than fits in memory. What goes over the limit becomes a geometry
//! failure and the rest of the model still opens.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use clareza_i18n::t;

use crate::{GeomError, GeomResult, invalid};

/// Recursion limit for items that can contain items. Legitimate chains
/// (successive cuts of a wall, for example) stay well below this.
const MAX_GEOM_DEPTH: usize = 64;

/// Work allowed inside a single item (see [`weigh`]).
const MAX_WORK: usize = 4_000_000;

/// Weight of a boolean operation: at most 2,000 per item.
pub(crate) const BOOLEAN_WORK: usize = 2_000;

/// Cost of an item in points, even without any: copies of nothing also take
/// time.
pub(crate) const ITEM_POINTS: usize = 200;

/// Points allowed in a model, whatever its size.
const BASE_POINTS: usize = 100_000_000;

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static WORK: Cell<usize> = const { Cell::new(0) };
    static POINTS: RefCell<Option<Budget>> = const { RefCell::new(None) };
}

/// Per-thread recursion limit for items that can contain items
/// (`IfcBooleanResult`, `IfcCsgSolid`, `IfcCompositeCurve`...). A malformed
/// file in which an item points to itself would overflow the stack and crash
/// the whole program; with the limit it becomes a geometry failure.
pub(crate) struct DepthGuard;

impl DepthGuard {
    pub(crate) fn enter(what: &str) -> GeomResult<Self> {
        let depth = DEPTH.get();
        if depth >= MAX_GEOM_DEPTH {
            return Err(invalid(t!("geo-too-deep", what = what, n = MAX_GEOM_DEPTH)));
        }
        if depth == 0 {
            WORK.set(0);
        }
        weigh(1)?;
        DEPTH.set(depth + 1);
        Ok(DepthGuard)
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get().saturating_sub(1));
    }
}

/// Counts work done inside the current item. Two operands that both point to
/// the next pair double the work at each level: 64 levels would never end.
pub(crate) fn weigh(work: usize) -> GeomResult<()> {
    let total = WORK.get().saturating_add(work);
    if DEPTH.get() > 0 && total > MAX_WORK {
        return Err(too_large());
    }
    WORK.set(total);
    Ok(())
}

fn too_large() -> GeomError {
    invalid(t!("geo-too-large"))
}

/// Points that a model can still generate, shared by the threads.
#[derive(Clone)]
pub(crate) struct Budget(Arc<AtomicUsize>);

impl Budget {
    /// What is written out in the file takes at least one byte per point, so
    /// only what is generated or copied can run out of it.
    pub(crate) fn for_file(bytes: usize) -> Self {
        Self::new(BASE_POINTS.saturating_add(bytes))
    }

    pub(crate) fn new(points: usize) -> Self {
        Self(Arc::new(AtomicUsize::new(points)))
    }

    /// Runs `f` spending from this budget, restoring the previous one at the end
    /// (rayon can run another job on this thread during `f`).
    pub(crate) fn during<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<Budget>);
        impl Drop for Restore {
            fn drop(&mut self) {
                POINTS.with_borrow_mut(|p| *p = self.0.take());
            }
        }
        let _restore = Restore(POINTS.with_borrow_mut(|p| p.replace(self.clone())));
        f()
    }
}

/// Takes `points` from the model's budget.
pub(crate) fn spend(points: usize) -> GeomResult<()> {
    POINTS.with_borrow(|budget| {
        let Some(Budget(left)) = budget else {
            return Ok(());
        };
        let take = |left: usize| Some(left.saturating_sub(points));
        let before = (left.try_update(Ordering::Relaxed, Ordering::Relaxed, take)).unwrap_or(0);
        if before > points {
            Ok(())
        } else {
            Err(too_large())
        }
    })
}

/// The model already went over the limit: nothing else is generated.
pub(crate) fn is_spent() -> bool {
    POINTS.with_borrow(|b| (b.as_ref()).is_some_and(|b| b.0.load(Ordering::Relaxed) == 0))
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;
