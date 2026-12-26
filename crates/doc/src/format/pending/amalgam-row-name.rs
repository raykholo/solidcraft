//! Amalgamate source snapshots optionally retain `configuration_name`, the display name of
//! the selected row when read. New component names include it, and inspection can show it
//! without opening the tool. Missing means an older snapshot with no stored row label;
//! its geometry, identities and existing names stay unchanged. The last release warns about
//! the newer format and preserves fields it cannot read.
