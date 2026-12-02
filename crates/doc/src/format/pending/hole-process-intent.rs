//! A manufacturing-intent item's value for a mode can hold several named fields at once
//! (`"values": {"cnc": {"type": "fields", "fields": {"thread": {"type": "text", "value":
//! "M3x0.5"}, "depth": {"type": "number", "value": 6}}}}`, #21070), as the hole process kind
//! saves a thread for CNC and a heat-set insert for FDM on the same hole. One level of fields,
//! each a number, text or flag. A design without it opens and saves as before (the existing
//! number, text and flag values are unchanged). The last release opens a design that has it with
//! a warning about the newer format and keeps what it can't read.
