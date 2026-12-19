import catalog from './notices.json';

export type NoticeRole = 'alert' | 'status' | 'none';
export type NoticeTrigger = { kind: 'time'; ms: number } | { kind: 'next-input' };
export type NoticeLifetime =
  | { kind: 'cause' }
  | { kind: 'next-input' }
  | { kind: 'time'; ms: number }
  | { kind: 'first-of'; triggers: NoticeTrigger[] };

export type NoticeEntry = {
  role: NoticeRole;
  lifetime: NoticeLifetime;
  where: string;
  disappears: string;
};

export type NoticeId = keyof typeof catalog;

export const notices = catalog as Record<string, NoticeEntry>;

export function noticeEntry(id: string): NoticeEntry {
  const entry = notices[id];
  if (!entry) throw new Error(`Unknown notice id: ${id}`);
  return entry;
}

export function isNoticeId(id: string): id is NoticeId {
  return Object.hasOwn(notices, id);
}
