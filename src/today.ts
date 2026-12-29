// 今日の画面
import { button, durBox, esc, memoButton, pname, titleLink } from './html';
import { state } from './state';
import type { Frame, TodayTask, TodayView } from './types';

export function quickForm(v: Frame) {
  return `<div class="card quick"><form id="quick" class="row">
   <input class="t" name="title" placeholder="タスクを追加（Enterで登録）" required>
   <select name="projectId" aria-label="プロジェクト">${v.projects.map((p) => `<option value="${p.id}">${esc(p.name)}</option>`).join('')}</select>
   <label>工数 ${durBox('2h', 'name="est"')}</label>
   <label>期限 <input type="date" name="due"></label>
   <label>重要度 <select name="importance"><option value="3">高</option><option value="2" selected>中</option><option value="1">低</option></select></label>
   <button class="btn primary">追加</button></form></div>`;
}

function warning(label: string, titles: string[]) {
  return titles.length
    ? `<div class="card"><span class="bad">⚠ ${label} ${titles.length}件：</span>${titles.map(esc).join('、')}</div>`
    : '';
}

// 完了・保留のタスクは、今日の実績があるので残っている行
function actionCells(t: TodayTask) {
  const id = `data-id="${t.id}"`;
  if (t.done)
    return `<td><span class="ok">✓ 完了済み</span></td><td>${button('reopen', '未完了に戻す', id)}</td>`;
  if (t.held)
    return `<td><span class="warn">保留中</span></td><td>${button('release', '保留を解除', id)}</td>`;
  return `<td>${t.running ? button('stop', '■ 停止', '', 'primary') : button('start_task', '▶ 開始', id)}</td>
   <td>${button('complete', '✓ 完了', id)} ${button('hold', '保留', id)}</td>`;
}

// 使用中のプロジェクトから選ぶ。アーカイブ済みは現在値のときだけ残す
function projectSelect(v: TodayView, t: TodayTask) {
  const current = { id: t.projectId, name: t.project.name };
  const options = v.projects.some((p) => p.id === t.projectId)
    ? v.projects
    : [...v.projects, current];
  return `<span class="dot" style="background:${esc(t.project.color)}"></span><select data-change="field" data-field="projectId" data-id="${t.id}" data-k="project${t.id}" aria-label="プロジェクト">${options.map((p) => `<option value="${p.id}" ${p.id === t.projectId ? 'selected' : ''}>${esc(p.name)}</option>`).join('')}</select>`;
}

function listCard(v: TodayView) {
  const rows = v.list
    .map(
      (
        t,
      ) => `<tr data-row="${t.id}" class="${t.running ? 'running' : ''} ${t.done ? 'finished' : ''} ${state.detailId === t.id ? 'picked' : ''}">
   <td>${t.done ? '<span class="rank done" aria-label="完了">✓</span>' : `<span class="rank">${t.rank ?? ''}</span>`}</td>
   <td>${titleLink(t.id, t.title)}<div class="sub">期限 ${t.due ?? '—'}${t.startNote ? ` <span class="warn">${t.startNote}</span>` : ''} ${memoButton(t.id, 'Suzuri', 'mini')}</div></td>
   <td class="nowrap">${projectSelect(v, t)}</td><td class="num">${t.planned}</td>
   <td class="num">${durBox(t.est, `data-change="est" data-id="${t.id}" data-k="est${t.id}" aria-label="予定工数"`)}</td>
   <td class="num">${t.actual}</td>
   ${actionCells(t)}</tr>`,
    )
    .join('');
  return `<div class="card"><h2>今日やること ${v.todayLabel}</h2><table class="list">
   <tr><th>順</th><th>タスク</th><th>プロジェクト</th><th class="num">今日の予定</th><th class="num">予定工数</th><th class="num">実績</th><th>記録</th><th></th></tr>
   ${rows || '<tr><td colspan="8" class="sub">今日の予定はありません</td></tr>'}</table></div>`;
}

function recurrenceCard(v: TodayView) {
  if (!v.recurrences.length) return '';
  const rows = v.recurrences
    .map(
      (r) => `<tr class="${r.running ? 'running' : ''}">
   <td>${esc(r.name)}</td><td>${pname(r.project)}</td><td class="num">${r.planned}</td>
   <td class="num">${r.actual ? `<span class="ok">${r.actual}</span>` : '<span class="sub">—</span>'}</td>
   <td>${!v.isToday ? '' : r.running ? button('stop', '■ 停止') : button('start_recurrence', '▶ 開始', `data-id="${r.id}"`)}</td>
   <td>${r.actual ? '<span class="ok">✓ 記録済み</span>' : button('log_recurrence', '✓ 予定通り', `data-id="${r.id}"`)}</td></tr>`,
    )
    .join('');
  return `<div class="card"><h2>定例 ${v.dayLabel}</h2><table>
   <tr><th>タスク</th><th>プロジェクト</th><th class="num">予定</th><th class="num">実績</th><th>記録</th><th></th></tr>${rows}</table></div>`;
}

function summaryCard(v: TodayView) {
  const rows = v.summary
    .map((g, i) => {
      const records = g.records
        .map((e) => {
          const input = (field: string, value: string | null, label: string) =>
            `<input type="time" value="${value ?? ''}" data-change="times" data-id="${e.id}" data-field="${field}" data-k="today-${field}${e.id}" aria-label="${label}">`;
          return `<div class="rec">${input('start', e.start, '開始')}<span class="sub">〜${e.nextDay ? '翌' : ''}</span>${input('end', e.end, '終了')}
       ${button('delete_entry', '✕', `data-id="${e.id}" title="この記録を削除" aria-label="この記録を削除"`, 'x')}</div>`;
        })
        .join('');
      const adjust = g.adjust
        ? `<div><span class="warn">手修正 ${g.adjust}</span> <button class="link" data-act="reset_total" data-group="${i}">記録に戻す</button></div>`
        : '';
      return `<tr><td>${g.key.taskId ? titleLink(g.key.taskId, g.title) : esc(g.title)}</td><td>${pname(g.project)}</td><td>${records || '<span class="sub">—</span>'}</td>
     <td>${durBox(g.total, `data-change="total" data-group="${i}" data-k="total${g.key.taskId ?? `p${g.key.projectId}-${i}`}" aria-label="工数"`)}${adjust}</td></tr>`;
    })
    .join('');
  return `<div class="card"><div class="row" style="justify-content:space-between">
   <h2>実績 ${v.total} / ${v.work} ${v.missing ? `<span class="sub">（未入力 ${v.missing}）</span>` : ''}</h2>
   <input type="date" id="day" value="${v.day}" max="${v.today}" aria-label="実績の日付"></div>
   <table class="daytable"><tr><th>タスク</th><th>プロジェクト</th><th>開始〜終了</th><th>工数</th></tr>
   ${rows || '<tr><td colspan="4" class="sub">記録なし</td></tr>'}
   ${rows ? `<tr><th>合計</th><th></th><th></th><th>${v.total}</th></tr>` : ''}</table></div>`;
}

export const todayScreen = (v: TodayView) =>
  quickForm(v) +
  warning('実施日の確認が必要', v.needStart) +
  warning('期限に間に合わない見込み', v.late) +
  listCard(v) +
  recurrenceCard(v) +
  summaryCard(v);
