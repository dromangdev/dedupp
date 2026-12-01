// Accessible Sortable Table Controller for Playlist Studio
// Uses <th scope="col" data-type="..."><button type="button">, aria-sort only on active column,
// existing <tr> DOM node reordering (moveBefore / append), and live region announcements.

const COLLATOR = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function attachSortableHeaders(table, { onSorted, getOrderIds, announce }) {
  if (!table) return () => {};
  const headers = [...table.querySelectorAll('thead th[data-sort-col]')];
  const tbody = table.querySelector('tbody');
  if (!tbody || headers.length === 0) return () => {};

  const abortCtrl = new AbortController();
  const { signal } = abortCtrl;

  function sortByColumn(th) {
    const colIdx = Number(th.dataset.sortCol);
    const dataType = th.dataset.type || 'string';
    const current = th.getAttribute('aria-sort');
    const nextDir = current === 'ascending' ? 'descending' : 'ascending';

    // Keep aria-sort only on the active header; omit cleanly from inactive columns
    headers.forEach((h) => h.removeAttribute('aria-sort'));
    th.setAttribute('aria-sort', nextDir);

    const rows = [...tbody.querySelectorAll('tr.studio-row')];
    const dirMult = nextDir === 'ascending' ? 1 : -1;

    rows.sort((a, b) => {
      const cellA = a.children[colIdx];
      const cellB = b.children[colIdx];
      const valA = cellA?.dataset.sortVal ?? cellA?.textContent?.trim() ?? '';
      const valB = cellB?.dataset.sortVal ?? cellB?.textContent?.trim() ?? '';

      if (dataType === 'number') {
        const na = Number(valA) || 0;
        const nb = Number(valB) || 0;
        if (na !== nb) return (na - nb) * dirMult;
      } else {
        const cmp = COLLATOR.compare(valA, valB);
        if (cmp !== 0) return cmp * dirMult;
      }
      return 0;
    });

    for (const row of rows) {
      if (typeof tbody.moveBefore === 'function') {
        tbody.moveBefore(row, null);
      } else {
        tbody.append(row);
      }
    }

    const colLabel = th.querySelector('button')?.textContent?.trim() || 'Columna';
    const dirLabel = nextDir === 'ascending' ? 'ascendente' : 'descendente';
    announce?.(`Ordenado por ${colLabel} (${dirLabel})`);
    onSorted?.(getOrderIds ? getOrderIds(tbody) : []);
  }

  headers.forEach((th) => {
    const btn = th.querySelector('button');
    if (!btn) return;
    btn.addEventListener(
      'click',
      () => sortByColumn(th),
      { signal }
    );
  });

  return () => abortCtrl.abort();
}
