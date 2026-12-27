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
export const titleLink = (id: number, title: string) =>
  `<button class="link" data-act="open" data-id="${id}">${esc(title)}</button>`;
export const durBox = (value: string, attr: string) =>
  `<input class="dur" value="${esc(value)}" placeholder="1h30m" ${attr}>`;
export const statusHtml = (list: Status[]) =>
  list.map((s) => `<span class="${s.tone}">${s.text}</span>`).join(' ');
export const rowAttr = (id: number) =>
  `data-row="${id}" class="${state.detailId === id ? 'picked' : ''}"`;
