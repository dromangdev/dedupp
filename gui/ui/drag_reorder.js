// Pointer & Keyboard Drag-and-Drop Row Reordering for Playlist Studio
// Dedicated drag handle (touch-action: none), setPointerCapture, layout midpoint check,
// moveBefore / before fallback, and FLIP animation respecting prefers-reduced-motion.

const REDUCED_MOTION = () =>
  typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

export function attachPlaylistDragReorder(tbody, { onReordered, getRowId, announce }) {
  if (!tbody) return () => {};

  let state = null;
  const abortCtrl = new AbortController();
  const { signal } = abortCtrl;

  function findDropTarget(clientY) {
    const scrollBox = tbody.closest('.studio-table-scroll');
    const scrollTop = scrollBox ? scrollBox.scrollTop : 0;
    const rows = [...tbody.querySelectorAll('tr.studio-row')].filter(
      (r) => !state || r !== state.row
    );
    if (!rows.length) return null;

    const firstRect = rows[0].getBoundingClientRect();
    const tbodyTop = tbody.getBoundingClientRect().top;

    for (const row of rows) {
      // Layout midpoint unaffected by CSS transform transitions
      const rect = row.getBoundingClientRect();
      const midY = rect.top + rect.height / 2;
      if (clientY < midY) {
        return { targetRow: row, position: 'before', scrollTop, tbodyTop, firstRect };
      }
    }
    return { targetRow: rows[rows.length - 1], position: 'after' };
  }

  function clearDropIndicators() {
    tbody.querySelectorAll('[data-drop]').forEach((el) => el.removeAttribute('data-drop'));
  }

  function applyFlip(movedRow, oldTops, newOrderRows) {
    if (!REDUCED_MOTION()) {
      for (const r of newOrderRows) {
        const prevTop = oldTops.get(r);
        if (prevTop === undefined) continue;
        const deltaY = prevTop - r.getBoundingClientRect().top;
        if (Math.abs(deltaY) < 1) continue;
        r.style.transition = 'none';
        r.style.transform = `translateY(${deltaY}px)`;
        requestAnimationFrame(() => {
          r.style.transition = 'transform 160ms cubic-bezier(0.2, 0.8, 0.2, 1)';
          r.style.transform = '';
          r.addEventListener(
            'transitionend',
            () => {
              r.style.transition = '';
            },
            { once: true }
          );
        });
      }
    }
    movedRow?.focus?.();
  }

  function finishDrag(cancelled) {
    if (!state) return;
    const { row, pointerId, handle } = state;
    try {
      handle?.releasePointerCapture?.(pointerId);
    } catch {}

    clearDropIndicators();
    row.classList.remove('studio-row--dragging');
    tbody.classList.remove('is-dragging-list');
    row.removeAttribute('aria-grabbed');

    if (!cancelled && state.dropTarget) {
      const { targetRow, position } = state.dropTarget;
      if (targetRow && targetRow !== row) {
        const allRows = [...tbody.querySelectorAll('tr.studio-row')];
        const oldTops = new Map(allRows.map((r) => [r, r.getBoundingClientRect().top]));

        const refNode = position === 'before' ? targetRow : targetRow.nextElementSibling;
        if (typeof tbody.moveBefore === 'function') {
          tbody.moveBefore(row, refNode);
        } else if (refNode) {
          refNode.before(row);
        } else {
          tbody.append(row);
        }

        const updatedRows = [...tbody.querySelectorAll('tr.studio-row')];
        applyFlip(row, oldTops, updatedRows);
        const orderedIds = updatedRows.map((r) => getRowId(r)).filter(Boolean);
        onReordered?.(orderedIds);
        announce?.('Orden de pista actualizado');
      }
    }

    state = null;
  }

  tbody.addEventListener(
    'pointerdown',
    (e) => {
      if (e.button !== 0 || state) return;
      const handle = e.target.closest('.drag-handle');
      if (!handle) return;
      const row = handle.closest('tr.studio-row');
      if (!row) return;

      e.preventDefault();
      handle.setPointerCapture?.(e.pointerId);
      row.classList.add('studio-row--dragging');
      tbody.classList.add('is-dragging-list');
      row.setAttribute('aria-grabbed', 'true');

      state = {
        pointerId: e.pointerId,
        row,
        handle,
        dropTarget: null,
      };
    },
    { signal }
  );

  tbody.addEventListener(
    'pointermove',
    (e) => {
      if (!state || e.pointerId !== state.pointerId) return;
      const scrollBox = tbody.closest('.studio-table-scroll');
      if (scrollBox) {
        const boxRect = scrollBox.getBoundingClientRect();
        const edge = 36;
        if (e.clientY < boxRect.top + edge) {
          scrollBox.scrollTop -= 12;
        } else if (e.clientY > boxRect.bottom - edge) {
          scrollBox.scrollTop += 12;
        }
      }
      const target = findDropTarget(e.clientY);
      clearDropIndicators();
      if (target?.targetRow) {
        target.targetRow.setAttribute('data-drop', target.position);
        state.dropTarget = target;
      }
    },
    { signal }
  );

  tbody.addEventListener(
    'pointerup',
    (e) => {
      if (!state || e.pointerId !== state.pointerId) return;
      finishDrag(false);
    },
    { signal }
  );

  tbody.addEventListener(
    'pointercancel',
    (e) => {
      if (!state || e.pointerId !== state.pointerId) return;
      finishDrag(true);
    },
    { signal }
  );

  tbody.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'Escape' && state) {
        e.preventDefault();
        finishDrag(true);
        return;
      }
      const handle = e.target.closest('.drag-handle');
      if (!handle) return;
      const row = handle.closest('tr.studio-row');
      if (!row) return;

      if (e.key === 'ArrowUp' && row.previousElementSibling) {
        e.preventDefault();
        const prev = row.previousElementSibling;
        if (typeof tbody.moveBefore === 'function') tbody.moveBefore(row, prev);
        else prev.before(row);
        handle.focus();
        const ids = [...tbody.querySelectorAll('tr.studio-row')].map((r) => getRowId(r)).filter(Boolean);
        onReordered?.(ids);
        announce?.('Pista movida arriba');
      } else if (e.key === 'ArrowDown' && row.nextElementSibling) {
        e.preventDefault();
        const afterNext = row.nextElementSibling.nextElementSibling;
        if (typeof tbody.moveBefore === 'function') tbody.moveBefore(row, afterNext);
        else if (afterNext) afterNext.before(row);
        else tbody.append(row);
        handle.focus();
        const ids = [...tbody.querySelectorAll('tr.studio-row')].map((r) => getRowId(r)).filter(Boolean);
        onReordered?.(ids);
        announce?.('Pista movida abajo');
      }
    },
    { signal }
  );

  return () => abortCtrl.abort();
}
