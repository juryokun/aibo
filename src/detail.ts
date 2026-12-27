// タスク詳細パネル
import { button, durBox, esc, statusHtml } from './html';
import { state } from './state';
import type { Detail } from './types';

export function detailPanel(d: Detail) {
  const key = (name: string) => `data-k="${name}"`;
  const field = (name: string, label: string, type: string, value: string) =>
    `<label>${label}<input type="${type}" value="${esc(value)}" data-change="field" data-field="${name}" data-id="${d.id}" ${key(name)}></label>`;
  const select = (
    name: string,
    label: string,
    options: [string | number, string][],
    current: string | number,
  ) =>
    `<label>${label}<select data-change="field" data-field="${name}" data-id="${d.id}" ${key(name)}>${options.map(([v, l]) => `<option value="${v}" ${String(v) === String(current) ? 'selected' : ''}>${esc(l)}</option>`).join('')}</select></label>`;
  const id = `data-id="${d.id}"`;
  const actions = d.done
    ? `<span class="ok">✓ 完了済み ${d.done}</span>${button('reopen', '未完了に戻す', id)}`
    : `${d.running ? button('stop', '■ 停止', '', 'primary') : button('start_task', '▶ タイマー開始', id, 'primary')}
       ${button('complete', '✓ 完了', id)}${d.held ? button('release', '保留を解除', id) : button('hold', '保留にする', id)}`;
  const status = d.done
    ? ''
    : d.status
      ? statusHtml(d.status)
      : '<span class="warn">保留中（再開日未定）</span>';
  const days =
    d.days
      .map(
        (day, i) => `<div class="day"><div class="dayhead"><b>${day.label}</b>
     ${day.adjust ? `<span class="warn">手修正 ${day.adjust}</span><button class="link" data-act="reset_total" data-day="${i}">記録に戻す</button>` : ''}
     <label>合計 ${durBox(day.total, `data-change="total" data-day="${i}" ${key('total' + day.date)} aria-label="${day.label}の合計"`)}</label></div>
    ${day.records
      .map((e) => {
        const time = (name: string, value: string | null, label: string) =>
          `<input type="time" value="${value ?? ''}" data-change="times" data-id="${e.id}" data-field="${name}" ${key(name + e.id)} aria-label="${label}">`;
        return `<div class="rec">${time('start', e.start, '開始')}<span class="sub">〜${e.nextDay ? '翌' : ''}</span>${time('end', e.end, '終了')}
       ${durBox(e.duration, `data-change="minutes" data-id="${e.id}" ${key('min' + e.id)} aria-label="工数"`)}
       ${button('delete_entry', '✕', `data-id="${e.id}" title="この記録を削除" aria-label="この記録を削除"`, 'x')}
       ${e.memo || e.overlaps ? `<span class="sub note">${esc(e.memo)}${e.overlaps ? ' <span class="warn">⚠ 時間が重複</span>' : ''}</span>` : ''}</div>`;
      })
      .join('')}</div>`,
      )
      .join('') || '<p class="sub">記録なし</p>';

  return `<div class="row" style="margin-bottom:10px">${button('close', '✕ 閉じる', 'title="Escでも閉じます"')}${actions}</div>
  <div class="card"><div class="grid">
   <label style="grid-column:1/-1">タスク名<input value="${esc(d.title)}" data-change="field" data-field="title" ${id} ${key('title')}></label>
   ${select(
     'projectId',
     'プロジェクト',
     d.projects.map((p): [number, string] => [p.id, p.name]),
     d.projectId,
   )}
   ${select(
     'importance',
     '重要度',
     [
       [3, '高'],
       [2, '中'],
       [1, '低'],
     ],
     d.importance,
   )}
   ${field('due', '期限', 'date', d.due)}${field('startDate', '日付', 'date', d.startDate)}
   ${select(
     'startType',
     '日付の種類',
     [
       ['after', '着手可能日'],
       ['on', '実施日'],
     ],
     d.startType,
   )}
   <label>ピン留め（最優先）<span><input type="checkbox" style="width:auto" data-change="field" data-field="pinned" ${id} ${key('pinned')} ${d.pinned ? 'checked' : ''}></span></label>
   ${d.done ? field('doneDate', '完了日', 'date', d.doneDate) : ''}
   ${d.held ? field('holdReason', '保留の理由・待ち相手', 'text', d.holdReason) + field('resumeDate', '再開予定日', 'date', d.resumeDate) : ''}
  </div></div>
  <div class="card"><h2>工数と見込み</h2><div class="grid stat">
   <label>予定工数${durBox(d.est, `data-change="field" data-field="est" ${id} ${key('est')}`)}</label>
   <label>残り工数${durBox(d.remain, `data-change="field" data-field="remain" ${id} ${key('remain')}`)}</label>
   <div class="sub">実績<b>${d.actual}</b>${d.adjust ? `うち手修正 ${d.adjust}` : ''}</div>
   <div class="sub">予定との差（実績＋残り−予定）<b class="${d.over ? 'bad' : ''}">${d.gap}</b></div>
   <div class="sub">終了見込み<b>${d.end ?? '—'}</b>${status}</div></div>
   ${d.alloc ? `<p class="sub" style="margin-bottom:0">割当予定：${d.alloc.join(' ／ ')}</p>` : ''}</div>
  <div class="card"><h2>メモ・リンク ${d.webUrl ? `<button class="link" data-act="open_url" ${id}>🔗 開く</button>` : ''}</h2>
   <div class="grid" style="grid-template-columns:1fr"><textarea rows="5" placeholder="作業内容・決定事項など" data-change="field" data-field="memo" ${id} ${key('memo')}>${esc(d.memo)}</textarea>
   <input type="url" placeholder="https://（チケットや資料のURL）" value="${esc(d.url)}" data-change="field" data-field="url" ${id} ${key('url')}></div></div>
  <div class="card"><h2>日ごとの実績</h2>${days}
   <form id="detailAdd" class="addrec"><div class="sub">記録を追加</div>
   <div class="row"><input type="date" name="date" value="${d.today}" max="${d.today}" aria-label="日付" required></div>
   <div class="row"><input type="time" name="from" aria-label="開始"><span class="sub">〜</span><input type="time" name="to" aria-label="終了"><span class="sub">または</span>${durBox('', 'name="value" aria-label="工数"')}</div>
   <div class="row"><input name="memo" placeholder="メモ（任意）" style="flex:1;min-width:8em"><button class="btn primary">追加</button></div>
   </form></div>
  <div class="row">${button('delete_task', state.confirmDelete ? '本当に削除する' : 'タスクを削除', id, 'bad')}
   ${state.confirmDelete ? '<span class="sub">記録済みの工数は、タスク名をメモにして残します。元に戻せません。</span>' : ''}</div>`;
}
