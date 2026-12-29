// タスク一覧の画面
import {
  button,
  esc,
  memoButton,
  pname,
  rowAttr,
  statusHtml,
  titleLink,
} from './html';
import { quickForm } from './today';
import type { DoneTasksView, OpenTasksView, Option, TasksView } from './types';

type Filtered = {
  state: 'open' | 'done';
  projectId: number | null;
  from: string;
  to: string;
  options: Option[];
};

export const projectFilter = (v: Pick<Filtered, 'projectId' | 'options'>) =>
  `<select data-change="project" data-k="project" aria-label="プロジェクトで絞り込み"><option value="">全プロジェクト</option>${v.options.map((p) => `<option value="${p.id}" ${p.id === v.projectId ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}</select>`;

export function filterBar(v: Filtered, extra = '') {
  const seg = [
    ['open', '未完了'],
    ['done', '完了'],
  ]
    .map(([k, l]) =>
      button('state', l, `data-value="${k}"`, v.state === k ? 'primary' : ''),
    )
    .join('');
  const date = (name: 'from' | 'to', label: string) =>
    `<input type="date" value="${v[name]}" data-change="range" data-field="${name}" data-k="${name}" aria-label="${label}">`;
  const range =
    v.state !== 'done'
      ? ''
      : `<span class="sub">完了日</span>${date('from', '完了日の開始')} 〜 ${date('to', '完了日の終了')}
    ${[
      ['this', '今月'],
      ['last', '先月'],
      ['all', '全期間'],
    ]
      .map(
        ([k, l]) =>
          `<button class="link" data-act="range" data-value="${k}">${l}</button>`,
      )
      .join('')}`;
  return `<div class="row filters">${seg}
    ${projectFilter(v)}${range}${extra}</div>`;
}

function openTable(v: OpenTasksView) {
  const rows = v.rows
    .map(
      (t) => `<tr ${rowAttr(t.id)}><td><span class="rank">${t.rank}</span></td>
   <td class="name">${t.pinned ? '📌 ' : ''}${titleLink(t.id, t.title)}<div class="sub">${pname(t.project)} ・ 重要度${t.importance}${t.start ? ` ・ ${t.start}` : ''} ${memoButton(t.id, 'Suzuri', 'mini')}</div></td>
   <td>${t.due ?? '—'}</td><td>${t.end ?? '—'}<div>${statusHtml(t.status)}</div></td>
   <td class="num">${t.est}</td><td class="num">${t.actual}</td></tr>`,
    )
    .join('');
  const held = v.held
    .map(
      (
        t,
      ) => `<tr ${rowAttr(t.id)}><td class="name">${titleLink(t.id, t.title)}<div class="sub">${esc(t.reason || '理由未入力')} ${memoButton(t.id, 'Suzuri', 'mini')}</div></td>
   <td>${t.resume ?? '未定'}</td><td>${t.due ?? '—'}</td>
   <td>${t.status ? `${t.end ?? '—'}<div>${statusHtml(t.status)}</div>` : '<span class="warn">計算対象外</span>'}</td></tr>`,
    )
    .join('');
  return `<table class="tasklist pin-head">
   <tr><th>順</th><th>タスク</th><th>期限</th><th>終了見込み</th><th class="num">予定</th><th class="num">実績</th></tr>
   ${rows || '<tr><td colspan="6" class="sub">条件に合うタスクはありません</td></tr>'}</table></div>
   ${held ? `<div class="card"><h2>保留中 ${v.held.length}件</h2><table><tr><th>タスク</th><th>再開予定日</th><th>期限</th><th>終了見込み</th></tr>${held}</table>` : ''}`;
}

function doneTable(v: DoneTasksView) {
  const rows = v.rows
    .map(
      (
        t,
      ) => `<tr ${rowAttr(t.id)}><td class="name">${titleLink(t.id, t.title)}<div class="sub">${pname(t.project)} ${memoButton(t.id, 'Suzuri', 'mini')}</div></td>
   <td>${t.doneDate}</td><td>${t.due ?? '—'}${t.overdue ? '<div class="bad">期限超過</div>' : ''}</td>
   <td class="num">${t.est}</td><td class="num">${t.actual}</td></tr>`,
    )
    .join('');
  return `<table class="pin-head">
   <tr><th>タスク</th><th>完了日</th><th>期限</th><th class="num">予定</th><th class="num">実績</th></tr>
   ${rows || '<tr><td colspan="5" class="sub">条件に合う完了タスクはありません</td></tr>'}</table>`;
}

const summary = (v: TasksView) =>
  v.state === 'done'
    ? `${v.rows.length}件 ・ 予定 ${v.estTotal} ・ 実績 ${v.actualTotal}`
    : `${v.rows.length}件（ルール順。順の番号は全体での順位）`;

export const tasksScreen = (v: TasksView) =>
  `${quickForm(v)}<div class="card"><h2>タスク一覧</h2><div class="pin-block">${filterBar(v)}<div class="sub">${summary(v)}</div></div>${v.state === 'done' ? doneTable(v) : openTable(v)}</div>`;
