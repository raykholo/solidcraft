<<<<<<< HEAD
//! Amalgamate keeps a tool's exact body records, role and face-name tables, source path,
//! configuration row identity and last-read digest. Its sketch and joint-origin seeds place those
//! saved bodies without reopening the tool file. A seed whose reference took another id, as in a
//! copied component, also keeps the name its copy's faces are known by. Every Remove role has cut
//! targets, every Add role has join targets; Remove is evaluated before Add. New bodies are not
//! yet placed. Joint origins now carry stable ids from the design's persistent counter; older
//! origins receive ids when their design opens, without moving them. Older designs have no
//! Amalgamate features and rebuild as before. The last release warns about the newer format,
//! opens what it understands and preserves the unknown feature records.
||||||| merged common ancestors
=======
//! Amalgamate keeps a tool's exact body records, role and face-name tables, source path,
//! configuration row identity and last-read digest. Its sketch and joint-origin seeds place
//! those saved bodies without reopening the tool file. Every Remove role has cut targets,
//! every Add role has join targets; Remove is evaluated before Add. New bodies optionally
//! share one linked component per tool, tag, configuration and parameters, with one occurrence
//! per seed. Joint origins now carry stable ids from the design's persistent counter; older
//! origins receive ids when their design opens, without moving them. Older designs have no
//! Amalgamate features and rebuild as before. The last release warns about the newer format,
//! opens what it understands and preserves the unknown feature records.
>>>>>>> d4418080da3801456bf5677ae739a1e5ebd7d83d
