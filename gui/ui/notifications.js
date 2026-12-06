// Top-layer Persistent Toast Notifications (popover="manual")
// Suppressed while a modal <dialog open> is displayed to preserve focus and avoid top-layer occlusion.

const ICONS = {
  success: '<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1Zm3.1 5.6-3.7 4a.7.7 0 0 1-1.02.02l-1.7-1.6a.7.7 0 1 1 .96-1.02l1.2 1.13 3.22-3.48a.7.7 0 0 1 1.04.95Z"/></svg>',
  warning: '<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8.7 2.2a.8.8 0 0 0-1.4 0L1.2 12.8a.8.8 0 0 0 .7 1.2h12.2a.8.8 0 0 0 .7-1.2L8.7 2.2ZM8 6c.4 0 .7.3.7.7v2.7a.7.7 0 1 1-1.4 0V6.7c0-.4.3-.7.7-.7Zm0 6.2a.85.85 0 1 1 0-1.7.85.85 0 0 1 0 1.7Z"/></svg>',
  error: '<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1Zm2.6 4.4a.7.7 0 0 1 0 1L9 8l1.6 1.6a.7.7 0 1 1-1 1L8 9l-1.6 1.6a.7.7 0 1 1-1-1L7 8 5.4 6.4a.7.7 0 1 1 1-1L8 7l1.6-1.6a.7.7 0 0 1 1 0Z"/></svg>',
  info: '<svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1Zm0 3.2a.9.9 0 1 1 0 1.8.9.9 0 0 1 0-1.8Zm.8 7.5a.7.7 0 1 1-1.4 0V7.4a.7.7 0 1 1 1.4 0v4.3Z"/></svg>',
};

const CLOSE_SVG = '<svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M4.3 4.3a.75.75 0 0 1 1.06 0L8 6.94l2.64-2.64a.75.75 0 1 1 1.06 1.06L9.06 8l2.64 2.64a.75.75 0 1 1-1.06 1.06L8 9.06l-2.64 2.64a.75.75 0 0 1-1.06-1.06L6.94 8 4.3 5.36a.75.75 0 0 1 0-1.06Z"/></svg>';

function layoutToasts(region) {
  if (!region) return;
  const openToasts = [...region.querySelectorAll('.studio-toast:popover-open')];
  let bottomOffset = 18;
  for (let i = openToasts.length - 1; i >= 0; i--) {
    const el = openToasts[i];
    el.style.setProperty('--toast-offset', `${bottomOffset}px`);
    bottomOffset += (el.offsetHeight || 56) + 10;
  }
}

export function showToast(message, variant = 'info', durationMs = 4600) {
  const region = document.getElementById('studio-toast-region');
  const srEl = document.getElementById('studio-toast-sr');
  if (!region || !message) return;

  // Suppress popovers when a modal dialog is open (top-layer safety)
  if (document.querySelector('dialog[open]')) {
    if (srEl) srEl.textContent = message;
    return;
  }

  const existing = region.querySelectorAll('.studio-toast');
  if (existing.length >= 4) {
    const oldest = existing[0];
    if (oldest && typeof oldest.hidePopover === 'function') {
      try { oldest.hidePopover(); } catch {}
    }
    oldest?.remove();
  }

  const toast = document.createElement('div');
  const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
  toast.id = id;
  toast.className = `studio-toast studio-toast--${variant}`;
  toast.setAttribute('popover', 'manual');

  const iconWrap = document.createElement('span');
  iconWrap.className = 'studio-toast-icon';
  iconWrap.innerHTML = ICONS[variant] || ICONS.info;

  const textEl = document.createElement('span');
  textEl.className = 'studio-toast-text';
  textEl.textContent = message;

  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.className = 'studio-toast-close';
  closeBtn.setAttribute('popovertarget', id);
  closeBtn.setAttribute('popovertargetaction', 'hide');
  closeBtn.setAttribute('aria-label', window.DeduppI18n?.t('common.close_notification') || 'Close');
  closeBtn.innerHTML = CLOSE_SVG;

  toast.append(iconWrap, textEl, closeBtn);
  region.appendChild(toast);

  if (srEl) srEl.textContent = message;

  const prevFocus = document.activeElement;
  let timerId = null;

  const dismiss = () => {
    if (timerId) {
      clearTimeout(timerId);
      timerId = null;
    }
    const toastHadFocus = toast.contains(document.activeElement);
    if (typeof toast.hidePopover === 'function') {
      try { toast.hidePopover(); } catch {}
    }
    toast.remove();
    layoutToasts(region);
    if (toastHadFocus && prevFocus && typeof prevFocus.focus === 'function' && document.contains(prevFocus)) {
      prevFocus.focus();
    }
  };

  closeBtn.addEventListener('click', (e) => {
    e.preventDefault();
    dismiss();
  });

  if (typeof toast.showPopover === 'function') {
    try {
      toast.showPopover();
    } catch {
      toast.style.display = 'flex';
    }
  }
  layoutToasts(region);

  if (durationMs > 0) {
    timerId = setTimeout(dismiss, durationMs);
  }
}
