//! Amalgamate source paths may name compiled tools with `builtin:press-in/…`. Their digest
//! records the compiled script text. Optional `press_in` source metadata keeps the evaluated
//! kind, thread and sheet thickness with the frozen snapshot for sheet warnings. Missing
//! metadata means an ordinary tool; older designs and sheet.hardware rebuild unchanged.
//! A build without a named tool still rebuilds the embedded bodies. The last release opens
//! this format with a warning and preserves fields it cannot read.
