// A front: a small server that stands before a machine's own, so that the world never learns where the machine is. Clients
// connect to the front's address. It writes the machine's address over its own, leaves the client's as it is, and sends the
// packet to the server the machine is on, through a Geneve tunnel within an encrypted WireGuard line. The answers come back
// the same way. Nothing here remembers a connection: what is written over what follows from the port alone. So the front can
// be started anew, and the machine can move to another server, and every connection goes on.
//
// The first two programs run on the front, the other three on a server that a machine behind it is on.
#include "packets.h"

static long (*const store_bytes)(struct __sk_buff *skb, __u32 at, const void *from, __u32 size, __u64 flags) = (void *)BPF_FUNC_skb_store_bytes;
static long (*const l3_sum)(struct __sk_buff *skb, __u32 at, __u64 from, __u64 to, __u64 size) = (void *)BPF_FUNC_l3_csum_replace;
static long (*const l4_sum)(struct __sk_buff *skb, __u32 at, __u64 from, __u64 to, __u64 flags) = (void *)BPF_FUNC_l4_csum_replace;
static long (*const set_tunnel)(struct __sk_buff *skb, struct bpf_tunnel_key *key, __u32 size, __u64 flags) = (void *)BPF_FUNC_skb_set_tunnel_key;
static long (*const get_tunnel)(struct __sk_buff *skb, struct bpf_tunnel_key *key, __u32 size, __u64 flags) = (void *)BPF_FUNC_skb_get_tunnel_key;
static long (*const redirect_neigh)(__u32 device, void *to, int size, __u64 flags) = (void *)BPF_FUNC_redirect_neigh;

// On the front: its card with the address that clients know, and the tunnel to the servers.
struct card { __u32 card, address, tunnel, pad; };
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 1); __type(key, __u32); __type(value, struct card); } card SEC(".maps");

// A machine behind the front, by its number, which is that of its tunnel: its address, and the server it is on. That one value
// is all that changes when the machine moves.
struct behind { __u32 machine, at; };
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 1024); __type(key, __u32); __type(value, struct behind); } behinds SEC(".maps");

// The ports that are open: by protocol and port of the front, whose machine's they are and which port that is there.
struct port { __u16 port; __u8 protocol, pad; };
struct door { __u32 number; __u16 port, pad; };
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 4096); __type(key, struct port); __type(value, struct door); } doors SEC(".maps");
// The same the other way round: the front's port, by the machine's number, and its own port and protocol.
struct inner { __u32 number; __u16 port; __u8 protocol, pad; };
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 4096); __type(key, struct inner); __type(value, __u16); } outers SEC(".maps");

// Which servers may answer for a machine: the one it is on, and one that it is on its way to or comes from.
struct may { __u32 number, server; };
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 4096); __type(key, struct may); __type(value, __u8); } mays SEC(".maps");

enum { IP = ETH_HLEN, IP_SUM = IP + 10, IP_SOURCE = IP + 12, IP_TARGET = IP + 16 };
enum { UNREACHABLE = 3, TOO_OLD = 11, WRONG = 12 };
#define ERROR_HOLDS 8 // an ICMP error's own head, before the packet it is about

inline int has_ports(__u8 protocol) { return protocol == IPPROTO_TCP || protocol == IPPROTO_UDP; }
inline __u32 sum_at(__u8 protocol) { return protocol == IPPROTO_TCP ? 16 : 6; }
// A UDP packet without a sum stays without one.
inline __u64 sum_flags(__u8 protocol) { return protocol == IPPROTO_UDP ? BPF_F_MARK_MANGLED_0 : 0; }

/** Writes another address and port into an IPv4 packet with ports: those it goes to, or those it comes from. */
inline int written_over(struct __sk_buff *skb, struct iphdr *ip, int target, __u32 address, __u16 was, __u16 port) {
  __u32 at = IP + ip->ihl * 4, old = target ? ip->daddr : ip->saddr, sum = at + sum_at(ip->protocol);
  __u64 flags = sum_flags(ip->protocol);
  if (l4_sum(skb, sum, old, address, flags | BPF_F_PSEUDO_HDR | 4) || l4_sum(skb, sum, was, port, flags | 2)) return 0;
  if (l3_sum(skb, IP_SUM, old, address, 4)) return 0;
  return !store_bytes(skb, target ? IP_TARGET : IP_SOURCE, &address, 4, 0) && !store_bytes(skb, at + (target ? 2 : 0), &port, 2, 0);
}

/** Sends a packet that has the machine's address already to the server the machine is on. */
inline int sent_after(struct __sk_buff *skb, struct card *c, __u32 number, struct behind *to) {
  // Hardware addresses as virtax gives them out: 02:00 and then the address.
  __u8 hardware[12] = { 2, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1 };
  __builtin_memcpy(hardware + 2, &to->machine, 4);
  if (store_bytes(skb, 0, hardware, sizeof hardware, 0)) return DROP;
  struct bpf_tunnel_key key = { .tunnel_id = number, .remote_ipv4 = __builtin_bswap32(to->at), .tunnel_ttl = 64 };
  if (set_tunnel(skb, &key, sizeof key, 0)) return DROP;
  return redirect(c->tunnel, 0);
}

/** On the front, an ICMP error about a packet the machine sent, such as that it is too large for a line on its way: the machine
 * has to hear it, and about the packet as it had sent it. */
inline int told(struct __sk_buff *skb, struct card *c, struct iphdr *ip) {
  __u32 at = IP + ip->ihl * 4, in = at + ERROR_HOLDS;
  __u8 kind; struct iphdr about;
  if (load_bytes(skb, at, &kind, 1) || (kind != UNREACHABLE && kind != TOO_OLD && kind != WRONG)) return NEXT;
  if (load_bytes(skb, in, &about, sizeof about) || about.version != 4 || about.saddr != c->address || !has_ports(about.protocol)) return NEXT;
  __u32 ports = in + about.ihl * 4;
  struct port outer = { .protocol = about.protocol };
  if (load_bytes(skb, ports, &outer.port, 2)) return NEXT;
  struct door *door = map_lookup(&doors, &outer);
  struct behind *to = door ? map_lookup(&behinds, &door->number) : 0;
  if (!to) return NEXT;
  // The sum of the packet it is about goes along with its address, so that together they change nothing in the error's own sum.
  __u16 port = door->port; __u32 machine = to->machine;
  if (l3_sum(skb, in + 10, about.saddr, machine, 4) || store_bytes(skb, in + 12, &machine, 4, 0)) return DROP;
  if (l4_sum(skb, at + 2, outer.port, port, 2) || store_bytes(skb, ports, &port, 2, 0)) return DROP;
  if (l3_sum(skb, IP_SUM, ip->daddr, machine, 4) || store_bytes(skb, IP_TARGET, &machine, 4, 0)) return DROP;
  return sent_after(skb, c, door->number, to);
}

/** On the front, at its card, what comes from the world. Everything that is for no open door is the front's own business. */
SEC("classifier") int front_in(struct __sk_buff *skb) {
  __u32 zero = 0; struct card *c = map_lookup(&card, &zero); struct iphdr ip; __u16 ports[2];
  if (!c || skb->protocol != htons(ETH_P_IP) || load_bytes(skb, IP, &ip, sizeof ip) || ip.version != 4 || ip.daddr != c->address) return NEXT;
  if (ip.frag_off & htons(0x1fff)) return NEXT; // a later piece of a packet has no ports
  if (ip.protocol == IPPROTO_ICMP) return told(skb, c, &ip);
  if (!has_ports(ip.protocol) || load_bytes(skb, IP + ip.ihl * 4, ports, 4)) return NEXT;
  struct port outer = { .port = ports[1], .protocol = ip.protocol };
  struct door *door = map_lookup(&doors, &outer);
  if (!door) return NEXT;
  struct behind *to = map_lookup(&behinds, &door->number);
  if (!to || !to->at || !written_over(skb, &ip, 1, to->machine, ports[1], door->port)) return DROP;
  return sent_after(skb, c, door->number, to);
}

/** On the front, at the tunnel, what a machine answers: it leaves from the front's own address and port. A server can say
 * something for its own machines alone, and from their open ports alone. */
SEC("classifier") int front_out(struct __sk_buff *skb) {
  __u32 zero = 0; struct card *c = map_lookup(&card, &zero); struct iphdr ip; __u16 ports[2]; struct bpf_tunnel_key key = {};
  if (!c || get_tunnel(skb, &key, sizeof key, 0)) return DROP;
  struct may may = { .number = key.tunnel_id, .server = __builtin_bswap32(key.remote_ipv4) };
  struct behind *from = map_lookup(&behinds, &may.number);
  if (!from || !map_lookup(&mays, &may)) return DROP;
  if (skb->protocol != htons(ETH_P_IP) || load_bytes(skb, IP, &ip, sizeof ip) || ip.version != 4 || ip.saddr != from->machine) return DROP;
  if ((ip.frag_off & htons(0x1fff)) || !has_ports(ip.protocol) || load_bytes(skb, IP + ip.ihl * 4, ports, 4)) return DROP;
  struct inner inner = { .number = may.number, .port = ports[0], .protocol = ip.protocol };
  __u16 *outer = map_lookup(&outers, &inner);
  if (!outer || !written_over(skb, &ip, 0, c->address, ports[0], *outer)) return DROP;
  return redirect_neigh(c->card, 0, 0, 0);
}

// On a server: the tunnel to the front, the machine's port and its address. While the machine moves away, `after` is the device
// that leads after it: then what still comes here by the front goes there, and nothing that the machine here sends does any more.
struct served { __u32 front, port, address, after; };
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 1); __type(key, __u32); __type(value, struct served); } served SEC(".maps");

// The connections that came by the front, when each was last used and who has said that it ends: their answers go back there. All
// others are not its business. One that has ended stays here, as its last words have to find their way too.
enum { WORLD_ENDED = 1, MACHINE_ENDED = 2 };
struct last { __u64 used, ended; };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, struct last); } fronted SEC(".maps");

// The TCP connections that did not come by the front: they need this server. Those with a neighbour in the machine's own cluster
// virtax does not note anywhere, so they are noted here.
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 65536); __type(key, struct flow); __type(value, struct last); } others SEC(".maps");

/** Notes a packet of a connection. What the machine resets has ended; a reset from elsewhere may be anybody's. */
inline void noted(void *map, struct seen *s, __u64 ends) {
  if (!s->flow.near_port) return;
  struct last *known = map_lookup(map, &s->flow), is = { .used = now() };
  if (known && !(s->flags & SYN)) is.ended = known->ended;
  if (s->flags & FIN) is.ended |= ends;
  if ((s->flags & RST) && ends == MACHINE_ENDED) is.ended = WORLD_ENDED | MACHINE_ENDED;
  map_update(map, &s->flow, &is, BPF_ANY);
}

inline struct served *serves(void) { __u32 zero = 0; return map_lookup(&served, &zero); }

/** On a server, what comes for the machine by the front: from the front itself, or, while it moves, by its old server. */
SEC("classifier") int served_line(struct __sk_buff *skb) {
  struct served *p = serves(); struct seen s;
  if (!p || !see(skb, 0, &s) || s.target != p->address) return DROP;
  noted(&fronted, &s, WORLD_ENDED);
  if (p->after) return redirect(p->after, 0);
  headers_first(skb);
  skb->mark = FROM_THE_FRONT;
  return redirect(p->port, 0);
}

/** At the machine's port, what goes in. What came by the front was let in there, by the ports that are open. */
SEC("classifier") int served_in(struct __sk_buff *skb) {
  struct seen s;
  if (skb->mark == FROM_THE_FRONT) { skb->mark = 0; return PASS; }
  if (!see(skb, 0, &s)) return NEXT;
  // The same client may come directly later on, from the same port.
  if (s.flow.protocol == IPPROTO_TCP && (s.flags & (SYN | ACK)) == SYN) map_delete(&fronted, &s.flow);
  if (s.flow.protocol == IPPROTO_TCP) noted(&others, &s, WORLD_ENDED);
  return NEXT;
}

/** What the machine sends: back to the front when it belongs to something that came from there. */
SEC("classifier") int served_out(struct __sk_buff *skb) {
  struct served *p = serves(); struct seen s;
  if (!p || skb->mark == FROM_THE_NEW || !see(skb, 1, &s) || s.source != p->address) return NEXT;
  if (!map_lookup(&fronted, &s.flow)) {
    if (s.flow.protocol == IPPROTO_TCP) noted(&others, &s, MACHINE_ENDED);
    return NEXT;
  }
  if (s.flow.protocol == IPPROTO_TCP && (s.flags & (SYN | ACK)) == SYN) { map_delete(&fronted, &s.flow); return NEXT; }
  if (p->after) return DROP;
  noted(&fronted, &s, MACHINE_ENDED);
  return redirect(p->front, 0);
}
