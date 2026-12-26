// The way of a machine's packets while it has two places: its old port, where the world still looks for it, and its new
// one, where it runs. Between the two lies a Geneve tunnel, which keeps every packet as it was, inside an encrypted
// WireGuard line. A machine's largest packet does not fit into one packet of that line: it is cut and joined again below the
// tunnel but within the line. Cut outside of it, the pieces are lost on much of the internet.
//
// Everything here goes before virtax's own programs at the same places, which decide as ever about all that is left to them.
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <linux/in.h>
#include <linux/ip.h>

#define SEC(name) __attribute__((section(name), used))
#define __uint(name, value) int (*name)[value]
#define __type(name, value) typeof(value) *name
#define inline static inline __attribute__((always_inline))
#define htons(n) __builtin_bswap16(n)
// What a program says: the next one decides, it goes on as it is, or it is dropped. Older headers have no names for this.
enum { NEXT = -1, PASS = 0, DROP = 2 };

static void *(*const map_lookup)(void *map, const void *key) = (void *)BPF_FUNC_map_lookup_elem;
static long (*const map_update)(void *map, const void *key, const void *value, __u64 flags) = (void *)BPF_FUNC_map_update_elem;
static long (*const map_delete)(void *map, const void *key) = (void *)BPF_FUNC_map_delete_elem;
static long (*const load_bytes)(const void *skb, __u32 at, void *to, __u32 size) = (void *)BPF_FUNC_skb_load_bytes;
static long (*const pull_data)(struct __sk_buff *skb, __u32 size) = (void *)BPF_FUNC_skb_pull_data;
static long (*const redirect)(__u32 device, __u64 flags) = (void *)BPF_FUNC_redirect;
static __u64 (*const now)(void) = (void *)BPF_FUNC_ktime_get_ns;

char LICENSE[] SEC("license") = "GPL";

// What ferry tells the programs. At the old place `forwards` sends what comes for the machine after it, and `gone` lets
// nothing out that the machine there sends, should somebody let it go on: it runs elsewhere by then. At the new place
// `settled` is the second, counted from the server's start, from which on nothing but TCP is taken for new.
struct place { __u32 line, port, address, forwards, gone, settled; };
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 1); __type(key, __u32); __type(value, struct place); } place SEC(".maps");

// One connection: the other side and the two ports.
struct flow { __u32 far; __u16 near_port, far_port; __u8 protocol, pad[3]; };

// At the new place: by which of the two a connection began, and so has to go on.
enum { BY_THE_OLD = 1, BY_THE_NEW = 2 };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, __u32); } ways SEC(".maps");

// At the old place: the connections that go on through it, when each was last used and who has said that it ends.
enum { WORLD_ENDED = 1, MACHINE_ENDED = 2 };
struct last { __u64 used; __u64 ended; };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, struct last); } open SEC(".maps");

#define FROM_THE_OLD 0x0fe44901
#define FROM_THE_NEW 0x0fe44902

inline struct place *here(void) { __u32 zero = 0; return map_lookup(&place, &zero); }

struct seen { struct flow flow; __u32 source, target; __u8 flags; };
enum { FIN = 1, SYN = 2, RST = 4, ACK = 16 };

/** Reads an IPv4 packet; `out` says whether the machine sent it. */
inline int see(struct __sk_buff *skb, int out, struct seen *s) {
  struct iphdr ip;
  if (skb->protocol != htons(ETH_P_IP) || load_bytes(skb, ETH_HLEN, &ip, sizeof ip) || ip.version != 4) return 0;
  __builtin_memset(s, 0, sizeof *s);
  s->source = ip.saddr; s->target = ip.daddr; s->flow.protocol = ip.protocol; s->flow.far = out ? ip.daddr : ip.saddr;
  if (ip.frag_off & htons(0x1fff)) return 1; // a later piece of a packet has no ports
  __u16 ports[2]; __u32 at = ETH_HLEN + ip.ihl * 4;
  if ((ip.protocol == IPPROTO_TCP || ip.protocol == IPPROTO_UDP) && !load_bytes(skb, at, ports, 4)) {
    s->flow.near_port = ports[out ? 0 : 1]; s->flow.far_port = ports[out ? 1 : 0];
  }
  if (ip.protocol == IPPROTO_TCP) load_bytes(skb, at + 13, &s->flags, 1);
  return 1;
}

/** Has the headers lie in the packet's first piece, as they do in what comes from a machine: virtax's programs read them
 * there and nowhere else, and what comes out of a tunnel may have them in a later piece. */
inline void headers_first(struct __sk_buff *skb) { pull_data(skb, skb->len < 128 ? skb->len : 128); }

/** Keeps count of the connections that go through the old place. */
inline void used(struct seen *s, __u64 ends) {
  if (s->flow.protocol != IPPROTO_TCP || !s->flow.near_port) return;
  if (s->flags & RST) { map_delete(&open, &s->flow); return; }
  struct last *known = map_lookup(&open, &s->flow), is = { .used = now() };
  if (known && !(s->flags & SYN)) is.ended = known->ended;
  if (s->flags & FIN) is.ended |= ends;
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
