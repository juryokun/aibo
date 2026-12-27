// 工数の画面
import { button, durBox, esc, pname, titleLink } from './html';
import { state } from './state';
import type { Breakdown, ReportView } from './types';

const picked = (projectId: number, date: string) =>
  state.cell?.projectId === projectId && state.cell.date === date ? 'sel' : '';

function monthTable(v: ReportView) {
  const head = v.days
    .map((d) => `<th class="num">${d.day}<br>${d.week}</th>`)
    .join('');
  const rows = v.rows
    .map(
      (
        r,
      ) => `<tr><td class="name">${pname(r.project)}<div class="sub">${esc(r.code)}</div></td><td class="num"><b>${r.total}</b></td>
     ${r.cells.map((c, i) => `<td class="cell ${picked(r.id, v.days[i].date)}" data-act="cell" data-project="${r.id}" data-date="${v.days[i].date}">${c ?? '<span class="sub">·</span>'}</td>`).join('')}</tr>`,
    )
    .join('');
  const totals = v.days
    .map(
      (d) => `<th class="num ${d.short ? 'warn' : ''}">${d.total ?? ''}</th>`,
    )
    .join('');
  return `<div id="wide"><table class="report"><tr><th class="name">プロジェクト</th><th class="num">月合計</th>${head}</tr>${rows}
   <tr><th class="name">合計</th><th class="num">${v.total}</th>${totals}</tr></table></div>`;
}

function breakdownCard(s: Breakdown) {
  const groups = s.groups
    .map(
      (
        g,
        i,
      ) => `<tr><td>${g.key.taskId ? titleLink(g.key.taskId, g.title) : `${esc(g.title)} <span class="sub">タスク外</span>`}</td>
     <td>${durBox(g.total, `data-change="total" data-cell="${i}" aria-label="工数"`)}</td>
     <td class="sub">記録 ${g.count}件 ${g.recorded}${g.adjust ? ` <span class="warn">手修正 ${g.adjust}</span>` : ''}</td>
     <td>${g.adjust ? button('reset_total', '記録に戻す', `data-cell="${i}"`) : ''}</td></tr>`,
    )
    .join('');
  const records = s.records
    .map((e) => {
      const time = (field: string, value: string | null, label: string) =>
        `<input type="time" value="${value ?? ''}" data-change="times" data-id="${e.id}" data-field="${field}" data-k="${field}${e.id}" aria-label="${label}">`;
      return `<tr><td>${time('start', e.start, '開始')}</td><td>${e.nextDay ? '<span class="sub">翌</span>' : ''}${time('end', e.end, '終了')}</td>
     <td>${durBox(e.duration, `data-change="minutes" data-id="${e.id}" aria-label="工数"`)}</td>
     <td>${pname(s.project)}</td><td>${esc(e.content)}${e.overlaps ? ' <span class="warn">⚠ 時間が重複</span>' : ''}</td>
     <td>${button('delete_entry', '削除', `data-id="${e.id}"`)}</td></tr>`;
    })
    .join('');
  return `<div class="card running"><h2>${s.label} ${pname(s.project)} の内訳</h2>
   <table><tr><th>タスク</th><th>工数</th><th>内訳</th><th></th></tr>
   ${groups || '<tr><td colspan="4" class="sub">記録なし</td></tr>'}
   ${groups ? `<tr><th>合計</th><th>${s.total}</th><th></th><th></th></tr>` : ''}</table>
   <details id="records" ${state.recordsOpen ? 'open' : ''} style="margin-top:12px"><summary>記録の明細（${s.records.length}件）</summary>
   <table><tr><th>開始</th><th>終了</th><th>工数</th><th>プロジェクト</th><th>内容</th><th></th></tr>
   ${records || '<tr><td colspan="6" class="sub">記録なし</td></tr>'}</table></details></div>`;
}

export const reportScreen = (v: ReportView) =>
  `<div class="card"><div class="row" style="justify-content:space-between"><h2>工数レポート</h2>
   <div class="row">${button('month', '‹ 前月', `data-value="${v.prevMonth}"`)}<b>${v.monthLabel}</b>${button('month', '翌月 ›', `data-value="${v.nextMonth}"`)}${button('month', '今月', 'data-value=""')}
   <select data-change="unit" data-k="unit" aria-label="表示単位"><option value="hm">h m</option><option value="min" ${v.unit === 'min' ? 'selected' : ''}>分</option></select></div></div>
   ${monthTable(v)}
   <div class="sub">セルをクリックすると内訳を修正できます。黄色の合計は、その日の勤務時間（半休などを反映）に満たない過去日です。</div></div>` +
  (v.selected ? breakdownCard(v.selected) : '');
