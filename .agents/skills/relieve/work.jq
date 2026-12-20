def unknown: "Earlier work unknown. Check the snapshot and session identity.";
def page($actor):
  INDEX(.threads[]; .id) as $threads |
  INDEX(.journal.tasks[]; .id) as $tasks |
  INDEX(.promises[]; .id) as $promises |
  [
    (.journal.tasks[] | .id as $task | .reports[] | select(.actor == $actor)
     | {kind: .outcome, id, task: $task, recorded_at}),
    ((.promises[], (.comments[] | select($promises[.id] == null)))
     | select(.actor == $actor)
     | .thread as $thread | $threads[$thread].target as $target
     | {kind: (if $promises[.id] then "promise" else "comment" end), id, recorded_at}
       + (if $target.kind == "task" then {task: $target.id} else {thread: $thread} end))
  ] | group_by(.kind) | map(sort_by(.recorded_at, .id) | reverse) |
  ($ARGS.named.page // "0" | tonumber) as $page |
  if length == 0 then "No matching records in this snapshot. Earlier work unknown."
  else
    (if any(.[]; length > $page + 1) then "More records. Increment --arg page N." else "Last page in this snapshot." end),
    (.[] | .[$page] // empty | del(.recorded_at)
     | if .task then .title = ($tasks[.task].revisions[-1].title[:36]) else . end
     | if (tojson | utf8bytelength) > 245 then del(.title) else . end
     | tojson | if utf8bytelength <= 245 then . else "Oversized record omitted." end)
  end;
$ARGS.named as $args |
([.sessions[] | select(
  if ($args.holder // "") != "" then .id == $args.holder
  else ($args.provider // "") != "" and .provider_session == $args.provider and .engine == $args.engine end
)] |
if length == 1 then .[0].id else null end) as $actor |
if $actor then page($actor) else unknown end
