import { invoke } from '@tauri-apps/api/core';
import type {
  BulkView,
  Cell,
  ReportView,
  Rule,
  SettingsView,
  Detail,
  GroupKey,
  PlanView,
  TaskFilter,
  TasksView,
  TodayView,
} from './types';

type Id = { id: number };
type Value = Id & { value: string };
type Total = { day: string; key: GroupKey };

/** 操作名ごとの引数と戻り値 */
interface Commands {
  version: [Record<string, never>, number];
  dev: [Record<string, never>, boolean];
  today: [{ day: string }, TodayView];
  tasks: [TaskFilter, TasksView];
  plan: [{ weeks: number; projectId: number | null }, PlanView];
  report: [{ month: string; cell: Cell | null }, ReportView];
  bulk: [
    TaskFilter & { lateOnly: boolean; sort: string; keep: number[] | null },
    BulkView,
  ];
  bulk_edit: [
    { edits: { id: number; field: string; value: string | boolean }[] },
    null,
  ];
  bulk_shift: [{ ids: number[]; days: string }, null];
  bulk_add: [{ title: string; projectId: number | null }, null];
  bulk_paste: [{ text: string; projectId: number | null }, string];
  bulk_apply: [Record<string, never>, null];
  bulk_discard: [Record<string, never>, null];
  settings: [{ from: string | null; to: string }, SettingsView];
  save_rules: [{ rules: Pick<Rule, 'key' | 'enabled'>[] }, null];
  set_work: [{ value: string }, null];
  set_urgent: [{ value: string }, null];
  add_exception: [
    { from: string; to: string; type: string; value: string },
    null,
  ];
  set_exception_type: [{ date: string; type: string }, null];
  set_exception_hours: [
    { date: string; kind: 'leave' | 'hours'; value: string },
    null,
  ];
  delete_exception: [{ date: string }, null];
  add_recurrence: [Record<string, never>, null];
  update_recurrence: [Value & { field: string }, null];
  delete_recurrence: [Id, null];
  add_project: [Record<string, never>, null];
  update_project: [Value & { field: string }, null];
  move_project_up: [Id, null];
  archive_project: [Id, null];
  restore_project: [Id, null];
  delete_project: [Id, null];
  detail: [Id, Detail | null];
  open_memo: [Id, string];
  add_task: [
    {
      title: string;
      projectId: number;
      est: string;
      due: string;
      importance: number;
    },
    null,
  ];
  update_task: [Id & { field: string; value: string | boolean }, null];
  start_task: [Id, null];
  start_recurrence: [Id, null];
  stop: [Record<string, never>, null];
  discard: [Record<string, never>, null];
  set_start: [{ time: string }, null];
  complete: [Id, null];
  reopen: [Id, null];
  hold: [Id, null];
  release: [Id, null];
  delete_task: [Id, null];
  log_recurrence: [Id & { day: string }, null];
  add_entry: [
    Id & {
      date: string;
      from: string;
      to: string;
      value: string;
      memo: string;
    },
    null,
  ];
  set_times: [Id & { start: string; end: string }, null];
  set_minutes: [Value, null];
  delete_entry: [Id, null];
  set_total: [Total & { value: string }, null];
  reset_total: [Total, null];
}

export type Command = keyof Commands;

export const call = <K extends Command>(
  name: K,
  args: Commands[K][0],
): Promise<Commands[K][1]> => invoke('call', { name, args });

/** それぞれのタスクのメモが Suzuri にあるか（ids の順）。Suzuri がなければ null */
export const memoExists = (ids: number[]): Promise<boolean[] | null> =>
  invoke('memo_exists', { ids });
