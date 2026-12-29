// 見込みの画面
import { button, esc, pname, rowAttr, statusHtml, titleLink } from './html';
import { projectFilter } from './tasks';
import type { PlanView } from './types';

export function planScreen(v: PlanView) {
  const head = v.days
    .map(
      (d) =>
        `<th class="${d.off ? 'off' : ''}" title="${d.title}">${d.month ? `${d.month}/` : ''}${d.day}<br>${d.week}${d.mark ? `<br><span class="warn">${d.mark}</span>` : ''}</th>`,
    )
    .join('');
  const rows = v.rows
    .map(
      (
        t,
      ) => `<tr ${rowAttr(t.id)}><td class="name"><div class="task">${t.rank ? `<span class="rank">${t.rank}</span>` : ''}<div class="sub proj">${pname(t.project)}</div><div class="title">${titleLink(t.id, t.title)}${t.held ? ' <span class="warn">保留</span>' : ''}</div><div class="sub end">見込み ${t.end ?? '—'}　${statusHtml(t.status)}</div></div></td>
   ${t.cells.map((c, i) => `<td class="${v.days[i].off ? 'off' : ''} ${c.due ? 'dl' : ''} ${c.on ? 'st' : ''}">${c.time ? `<div class="bar" style="background:${esc(t.project.color)}">${c.time}</div>` : ''}</td>`).join('')}</tr>`,
    )
    .join('');
  const weeks = [1, 2, 3, 4]
    .map((n) =>
      button(
        'weeks',
        `${n}週間`,
        `data-value="${n}"`,
        v.weeks === n ? 'primary' : '',
      ),
    )
    .join('');
  return `<div class="card"><h2>終了見込み</h2><div class="row filters">${weeks}${projectFilter(v)}</div>
   <div class="sub">1日の割当可能時間 ＝ 勤務 ${v.work} − その日の定例（半休・時間休・休出はその日の勤務時間で計算）。赤線は期限、黄線は実施日、数字はその日の割当時間。</div>
   <div id="wide"><table class="gantt"><tr><th class="name">タスク</th>${head}</tr>
   ${rows || `<tr><td class="sub name">${v.projectId === null ? '未完了のタスクはありません' : '条件に合うタスクはありません'}</td></tr>`}</table></div></div>`;
}
