// The way of a machine's packets while it has two places: its old port, where the world still looks for it, and its new
// one, where it runs. Between the two lies a Geneve tunnel, which keeps every packet as it was, inside an encrypted
// WireGuard line. A machine's largest packet does not fit into one packet of that line: it is cut and joined again below the
// tunnel but within the line. Cut outside of it, the pieces are lost on much of the internet.
//
// Everything here goes before virtax's own programs at the same places, which decide as ever about all that is left to them.
#include "packets.h"

// What ferry tells the programs. At the old place `forwards` sends what comes for the machine after it, and `gone` lets
// nothing out that the machine there sends, should somebody let it go on: it runs elsewhere by then. At the new place
// `settled` is the second, counted from the server's start, from which on nothing but TCP is taken for new.
struct place { __u32 line, port, address, forwards, gone, settled; };
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 1); __type(key, __u32); __type(value, struct place); } place SEC(".maps");

// At the new place: by which of the two a connection began, and so has to go on.
enum { BY_THE_OLD = 1, BY_THE_NEW = 2 };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, __u32); } ways SEC(".maps");

// At the old place: the connections that go on through it, when each was last used and who has said that it ends.
// A reset from the world is only noted: whether the machine takes it for one, it says itself when it is asked.
enum { WORLD_ENDED = 1, MACHINE_ENDED = 2, WORLD_RESET = 4 };
struct last { __u64 used; __u64 ended; };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, struct last); } open SEC(".maps");

inline struct place *here(void) { __u32 zero = 0; return map_lookup(&place, &zero); }

/** Keeps count of the connections that go through the old place, and of what else has ports. */
inline void used(struct seen *s, __u64 ends) {
  if ((s->flow.protocol != IPPROTO_TCP && s->flow.protocol != IPPROTO_UDP) || !s->flow.near_port) return;
  if ((s->flags & RST) && ends == MACHINE_ENDED) { map_delete(&open, &s->flow); return; }
  struct last *known = map_lookup(&open, &s->flow), is = { .used = now() };
  if (known && !(s->flags & SYN)) is.ended = known->ended & ~WORLD_RESET;
  if (s->flags & FIN) is.ended |= ends;
  if (s->flags & RST) is.ended |= WORLD_RESET;
  map_update(&open, &s->flow, &is, BPF_ANY);
}

/** At the old port, what comes for the machine: it goes after it. */
SEC("classifier") int old_port_in(struct __sk_buff *skb) {
  struct place *p = here(); struct seen s;
  if (!p || !p->forwards || !see(skb, 0, &s)) return NEXT;
  used(&s, WORLD_ENDED);
  return redirect(p->line, 0);
}

/** At the old port, what comes out of it: what the machine sent from its new place goes on to virtax. */
SEC("classifier") int old_port_out(struct __sk_buff *skb) {
  struct place *p = here();
  if (skb->mark == FROM_THE_NEW) { skb->mark = 0; return NEXT; }
  return p && p->gone ? DROP : NEXT;
}

/** At the old end of the line, what the machine answers: it enters the old port as if the machine still sat there. */
SEC("classifier") int old_line(struct __sk_buff *skb) {
  struct place *p = here(); struct seen s;
  if (!p || !p->forwards || !see(skb, 1, &s) || s.source != p->address) return DROP;
  used(&s, MACHINE_ENDED);
  headers_first(skb);
  skb->mark = FROM_THE_NEW;
  return redirect(p->port, BPF_F_INGRESS);
}

/** At the new end of the line, what came for the machine at its old place. */
SEC("classifier") int new_line(struct __sk_buff *skb) {
  struct place *p = here(); struct seen s;
  if (!p || !see(skb, 0, &s) || s.target != p->address) return DROP;
  __u32 way = BY_THE_OLD;
  map_update(&ways, &s.flow, &way, BPF_ANY);
  headers_first(skb);
  skb->mark = FROM_THE_OLD;
  return redirect(p->port, 0);
}

/** At the new port, what goes in: also what the new cluster itself has for the machine. */
SEC("classifier") int new_port_in(struct __sk_buff *skb) {
  if (skb->mark == FROM_THE_OLD) { skb->mark = 0; return PASS; }
  struct seen s;
  if (!see(skb, 0, &s)) return NEXT;
  __u32 way = BY_THE_NEW;
  map_update(&ways, &s.flow, &way, BPF_ANY);
  return NEXT;
}

/** What the machine sends: by its old place when it belongs to something that began there, by the new one otherwise. */
SEC("classifier") int new_port_out(struct __sk_buff *skb) {
  struct place *p = here(); struct seen s;
  if (!p || !p->forwards || !see(skb, 1, &s) || s.source != p->address) return NEXT;
  __u32 *known = map_lookup(&ways, &s.flow), way;
  if (s.flow.protocol == IPPROTO_TCP && (s.flags & (SYN | ACK)) == SYN) way = BY_THE_NEW;
  else if (known) way = *known;
  // TCP that nobody saw begin here began at the old place. Anything else does not say, so only time can tell.
  else way = s.flow.protocol == IPPROTO_TCP || now() / 1000000000 < p->settled ? BY_THE_OLD : BY_THE_NEW;
  if (!known || *known != way) map_update(&ways, &s.flow, &way, BPF_ANY);
  return way == BY_THE_NEW ? NEXT : redirect(p->line, 0);
}
