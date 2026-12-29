// 一括編集の画面
import { button, durBox, esc } from './html';
import { state } from './state';
import { filterBar } from './tasks';
import type { BulkRow, BulkView } from './types';

type Column = [string, string];

const OPEN_COLUMNS: Column[] = [
  ['title', 'タスク名'],
  ['projectId', 'プロジェクト'],
  ['importance', '重要度'],
  ['due', '期限'],
  ['startDate', '日付'],
  ['est', '予定'],
  ['pinned', '📌'],
  ['held', '保留'],
];
const DONE_COLUMNS: Column[] = [
  ['title', 'タスク名'],
  ['projectId', 'プロジェクト'],
  ['importance', '重要度'],
  ['due', '期限'],
  ['doneDate', '完了日'],
  ['est', '予定'],
];
const OPEN_OPS: Column[] = [
  ['startDate', '着手可能日を指定する'],
  ['startOn', '実施日を指定する'],
  ['startNone', '日付を解除する'],
  ['due', '期限を指定する'],
  ['shift', '期限をずらす'],
  ['dueNone', '期限をなしにする'],
  ['importance', '重要度を変える'],
];
const DONE_OPS: Column[] = [
  ['doneDate', '完了日を指定する'],
  ['importance', '重要度を変える'],
];

const options = (list: [string | number, string][], current: string | number) =>
  list
    .map(
      ([value, label]) =>
        `<option value="${value}" ${value === current ? 'selected' : ''}>${esc(label)}</option>`,
    )
    .join('');
const IMPORTANCE: [number, string][] = [
  [3, '高'],
  [2, '中'],
  [1, '低'],
];

function cell(v: BulkView, t: BulkRow, field: string, label: string) {
  const attr = `data-change="bcell" data-id="${t.id}" data-field="${field}" data-k="b${t.id}:${field}" aria-label="${label}"`;
  const date = (value: string) =>
    `<input type="date" value="${value}" ${attr}>`;
  switch (field) {
    case 'projectId': {
      const list = v.allProjects.filter(
        (p) => p.active || p.id === t.projectId,
      );
      return `<select ${attr}>${options(
        list.map((p) => [p.id, p.name]),
        t.projectId,
      )}</select>`;
    }
    case 'importance':
      return `<select ${attr}>${options(IMPORTANCE, t.importance)}</select>`;
    case 'pinned':
      return `<input type="checkbox" ${attr} ${t.pinned ? 'checked' : ''}>`;
    case 'held':
      return `<input type="checkbox" ${attr} ${t.held ? 'checked' : ''}>`;
    case 'due':
      return date(t.due);
    case 'doneDate':
      return date(t.doneDate);
    case 'startDate': {
      const type = `data-change="bcell" data-id="${t.id}" data-field="startType" data-k="b${t.id}:startType" aria-label="日付の種類"`;
      return `<span class="pair">${date(t.startDate)}<select ${type}>${options(
        [
          ['after', '着手可能日'],
          ['on', '実施日'],
        ],
        t.startType,
      )}</select></span>`;
    }
    case 'est':
      return durBox(t.est, attr);
    default:
      return `<input class="btitle" value="${esc(t.title)}" ${attr}>`;
  }
}

function operationBar(v: BulkView) {
  const done = v.state === 'done';
  const ops = done ? DONE_OPS : OPEN_OPS;
  const op = ops.some(([key]) => key === state.bulk.op)
    ? state.bulk.op
    : ops[0][0];
  state.bulk.op = op;
  let input = '';
  if (
    op === 'due' ||
    op === 'startDate' ||
    op === 'startOn' ||
    op === 'doneDate'
  )
    input = '<input type="date" name="value" aria-label="日付">';
  if (op === 'shift')
    input =
      '<span><input type="number" name="value" value="7" aria-label="日数"> 日後へ</span>';
  if (op === 'importance')
    input = `<select name="value" aria-label="重要度">${options(IMPORTANCE, 2)}</select>`;
  const projects = v.allProjects.filter((p) => p.active);
  return `<div class="row bulkbar" ${state.bulk.picked.size ? '' : 'hidden'}><b>${state.bulk.picked.size}件選択</b>${button('bulk_unpick', '選択を解除', '', 'link')}
   <form id="bulkProject" class="group"><span class="sub">プロジェクト</span><select name="value" aria-label="プロジェクト">${options(
     projects.map((p) => [p.id, p.name]),
     0,
   )}</select><button class="btn primary">変更</button></form>
   <span class="sep"></span><span class="sub">その他</span>
   <form id="bulkOp" class="group" data-op="${op}"><select name="op" data-change="bulkOp" data-k="bulkOp" aria-label="変更する内容">${options(ops, op)}</select>${input}<button class="btn">反映</button></form>
   <span class="others">${button('bulk_done', done ? '未完了に戻す' : '完了にする', '', 'link')}${button('bulk_revert', '変更を取り消す', '', 'link')}${button('bulk_delete', '削除', '', 'link bad')}</span></div>`;
}

function footer(v: BulkView) {
  const tone =
    v.lateAfter > v.lateNow ? 'bad' : v.lateAfter < v.lateNow ? 'ok' : '';
  const disabled = v.draftCount ? '' : 'disabled';
  return `<div class="card foot"><div class="row"><b>${v.draftCount}件の変更</b><span>遅延 ${v.lateNow}件 → <b class="${tone}">${v.lateAfter}件</b></span>
   <span style="margin-left:auto"></span>${button('bulk_discard', 'すべて取り消す', disabled)}${button('bulk_apply', '適用', disabled, 'primary')}</div></div>`;
}

export function bulkScreen(v: BulkView) {
  const done = v.state === 'done';
  const columns = done ? DONE_COLUMNS : OPEN_COLUMNS;
  const { picked, sort, note, pasteOpen } = state.bulk;
  const lateOnly = done
    ? ''
    : `<label><input type="checkbox" data-change="lateOnly" data-k="lateOnly" ${v.lateOnly ? 'checked' : ''}> 遅延のみ</label>`;
  const head = columns
    .map(
      ([key, label]) =>
        `<th class="${key === 'title' ? 'stick' : ''}">${button('bulk_sort', `${label}${sort === key ? ' ▼' : ''}`, `data-value="${key}"`, 'link')}</th>`,
    )
    .join('');
  const rows = v.rows
    .map(
      (t) => `<tr class="${t.isNew ? 'isnew' : ''} ${t.gone ? 'gone' : ''}">
     <td><input type="checkbox" data-change="pick" data-id="${t.id}" data-k="pick${t.id}" ${picked.has(t.id) ? 'checked' : ''} aria-label="選択"></td>
     ${columns.map(([key, label]) => `<td class="${key === 'title' ? 'stick' : ''} ${t.changed.includes(key) ? 'changed' : ''}">${cell(v, t, key, label)}</td>`).join('')}
     <td>${t.forecast.map((s) => `<span class="${s.tone}">${s.text}</span>`).join(' ')}</td></tr>`,
    )
    .join('');
  const last = done
    ? v.rows.length
      ? ''
      : `<tr><td colspan="${columns.length + 2}" class="sub">条件に合う完了タスクはありません</td></tr>`
    : `<tr class="newrow"><td>＋</td><td class="stick"><input class="btitle" data-change="bulkNew" data-field="title" data-k="bulkNew" placeholder="新しいタスク名を入力"></td><td colspan="${columns.length}" class="sub">入力して Enter で追加</td></tr>`;
  const paste = done
    ? ''
    : `<details id="pasteBox" ${pasteOpen ? 'open' : ''} style="margin-top:10px"><summary>表計算ソフトから貼り付けて追加</summary>
     <div class="sub">列の順：タスク名 / プロジェクト名 / 期限（2027-01-15）/ 予定工数（1h30m など） / 重要度（高・中・低）。タブ区切りで、タスク名以外は省略できます。</div>
     <form id="paste"><textarea name="text" rows="4" data-k="paste"></textarea><button class="btn">下書きに追加</button></form></details>`;
  const all = v.rows.length > 0 && v.rows.every((t) => picked.has(t.id));
  return `<div class="card"><h2>一括編集</h2><div class="pin-block">${filterBar(v, lateOnly)}${operationBar(v)}</div>
   <div id="wide"><table class="compact sheet pin-head"><tr><th><input type="checkbox" data-change="pickAll" data-k="pickAll" ${all ? 'checked' : ''} aria-label="すべて選択"></th>
   ${head}<th>${done ? '状態' : '終了見込み'}</th></tr>${rows}${last}</table></div>
   ${paste}${note ? `<div class="warn">${esc(note)}</div>` : ''}</div>${footer(v)}`;
}
