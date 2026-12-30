# Weighted routes over local identifiers (proposal, #154)

Candidate only: `set path to shortest path in routes from warehouse to shop`. No parser, interpreter or external access. The prototype identifies local nodes by u32 and measures edge cost in ViLok Number. It never interprets nodes as addresses.

Construct once from ordered unique nodes and edges. Directed edges are one-way; undirected edges store a reverse arc except for a self-loop. Unknown endpoints, duplicate directed pairs (including repeated undirected reversals), and negative weights fail. Zero is valid. Neighbors retain input edge order. Reachability ignores costs. Shortest path uses Dijkstra: settle the least cost first, break settlement ties by node declaration order, and never replace an equal-cost predecessor. A zero-cost cycle cannot create a cyclic predecessor chain. Unreachable returns no route; same-node returns cost zero and that node.

For edges 10→30 and 10→20 costing 1.25, then either node→40 costing 2.5, both totals equal 3.75. With nodes declared 10,20,30,40, the route is 10→20→40 even though neighbor 30 was listed first.

The host caps nodes, stored arcs (including reverse arcs), work per creation/query, and returned IDs. Construction charges linear ID and duplicate-arc scans; shortest path charges node initialization, repeated scans, arc visits and reconstruction. O(V² + E) shortest-path time and O(V + E) storage, with bounded fixed-width identifiers. Failure publishes no partial graph, path or mutation. Checked decimal overflow is an explicit error; the conservative prototype aborts when an explored relaxation overflows, even if a different route could fit. Limit or allocation failure is a host stop, never catchable by a future try block. Not a network, discovery, or mapping API.
