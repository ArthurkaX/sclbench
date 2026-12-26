# How you are asked

## What you get
One JSON object: the block (or a group of symbols), the lifted SCL (or STL when the block does
not lift), the interface with how often each variable is read and written, the calls of the block
with the actual parameters its callers pass, the callers' own names, the instance DBs, the lines of
other blocks that use the variable, and the names already accepted or proposed for neighbours. Names
of formal parameters that a callee got earlier are in the code: use them as evidence.
`to_name` lists the positional names you are asked to name. Name only those.

## Answer
Only this JSON, nothing before or after it:
{"names":[{"block":"FB10","var":"STAT3","name":"FillValveCmd","why":"set by IF LevelPv < LevelSp, drives Q4.0","comment":"Opens the filling valve"}]}
`block` is the block of the request; `var` is the positional name as listed in `to_name`. For a
group of symbols `block` is "SYMBOLS", `var` is the address as listed (M 10.3) and `type` may be
added (BOOL, INT, REAL, WORD) when the use shows it.

