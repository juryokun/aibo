// HTML を組み立てる部品
import { state } from './state';
import type { Project, Status } from './types';

const ESCAPES: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
};

export const esc = (s: string | number | null | undefined) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ESCAPES[c]);
export const pname = (p: Project) =>
  `<span class="dot" style="background:${esc(p.color)}"></span>${esc(p.name)}`;
export const button = (act: string, label: string, data = '', cls = '') =>
  `<button class="btn ${cls}" data-act="${act}" ${data}>${label}</button>`;
/** ボタンの見た目。文字は変えず、色と印で Suzuri のメモの有無を表す */
export function memoLook(id: number) {
  const { found, error } = state.memo;
  if (error) return { cls: 'memo-unknown', title: error };
  return found.has(id)
    ? { cls: 'has-memo', title: 'メモがあります' }
    : { cls: '', title: '' };
}
export function memoButton(id: number, label: string, cls = '') {
  const look = memoLook(id);
  return button(
    'open_memo',
    label,
    `data-id="${id}" data-memo="${id}" title="${esc(look.title)}"`,
    `${cls} ${look.cls}`,
  );
}
export const titleLink = (id: number, title: string) =>
  `<button class="link" data-act="open" data-id="${id}">${esc(title)}</button>`;
export const durBox = (value: string, attr: string) =>
  `<input class="dur" value="${esc(value)}" placeholder="1h30m" ${attr}>`;
export const statusHtml = (list: Status[]) =>
  list.map((s) => `<span class="${s.tone}">${s.text}</span>`).join(' ');
export const rowAttr = (id: number) =>
  `data-row="${id}" class="${state.detailId === id ? 'picked' : ''}"`;
