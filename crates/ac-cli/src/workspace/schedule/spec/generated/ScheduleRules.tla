---- MODULE ScheduleRules ----
EXTENDS Naturals
Due(now, next) == next <= now
ShouldStart(due, dangling) == due /\ ~dangling
Uncertain(dangling) == dangling
NextDue(finished, interval) == finished + interval
====
