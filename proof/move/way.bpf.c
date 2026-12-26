// The way of a machine's packets while it has two places: the old port, where the world still looks for it, and the new one,
// where it runs. Between the two goes a Geneve tunnel, which keeps every packet as it was, inside an encrypted WireGuard line.
// A machine's largest packet does not fit into one packet of that line. It is cut and joined again below the tunnel, within the
// line: cut outside of it, the pieces are lost on much of the internet.
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <linux/ip.h>
#include <linux/tcp.h>
#include <linux/in.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_endian.h>
char LICENSE[] SEC("license") = "GPL";
struct where { __u32 line, port, address, grace; };
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 1); __type(key, __u32); __type(value, struct where); } place SEC(".maps");
struct flow { __u32 far; __u16 near_port, far_port; __u8 protocol, pad[3]; };
enum { BY_THE_OLD = 1, BY_THE_NEW = 2 };
struct { __uint(type, BPF_MAP_TYPE_LRU_HASH); __uint(max_entries, 262144); __type(key, struct flow); __type(value, __u32); } ways SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_ARRAY); __uint(max_entries, 16); __type(key, __u32); __type(value, __u64); } counts SEC(".maps");
#define FROM_THE_OLD 0x0fe44901
static __always_inline void count(__u32 what) { __u64 *n = bpf_map_lookup_elem(&counts, &what); if (n) __sync_fetch_and_add(n, 1); }
static __always_inline struct where *at(void) { __u32 zero = 0; return bpf_map_lookup_elem(&place, &zero); }
struct seen { struct flow flow; __u32 source, target; __u8 opens; };
/** Reads an IPv4 packet that begins at `from`; `out` says whether the machine sent it. */
static __always_inline int see(struct __sk_buff *skb, __u32 from, int out, struct seen *s) {
  struct iphdr ip; if (bpf_skb_load_bytes(skb, from, &ip, sizeof ip) || ip.version != 4) return 0;
  __builtin_memset(s, 0, sizeof *s); s->source = ip.saddr; s->target = ip.daddr; s->flow.protocol = ip.protocol; s->flow.far = out ? ip.daddr : ip.saddr;
  if (ip.frag_off & bpf_htons(0x1fff)) return 1; // a later piece of a packet has no ports
  __u16 ports[2]; __u32 l4 = from + ip.ihl * 4;
  if ((ip.protocol == IPPROTO_TCP || ip.protocol == IPPROTO_UDP) && !bpf_skb_load_bytes(skb, l4, ports, 4)) { s->flow.near_port = ports[out ? 0 : 1]; s->flow.far_port = ports[out ? 1 : 0]; }
  if (ip.protocol == IPPROTO_TCP) { __u8 flags; if (!bpf_skb_load_bytes(skb, l4 + 13, &flags, 1)) s->opens = (flags & 0x12) == 0x02; }
  return 1;
}
/** Has the headers lie in the packet's first piece, as they do in what comes from a machine: virtax's programs read them there
 * and nowhere else, and what comes out of a tunnel may have them in a later piece. */
static __always_inline void headers_first(struct __sk_buff *skb) { bpf_skb_pull_data(skb, skb->len < 128 ? skb->len : 128); }
/** At the old port, what comes for the machine: it goes after it. */
SEC("tcx/egress") int old_port(struct __sk_buff *skb) {
  struct where *w = at(); if (!w || skb->protocol != bpf_htons(ETH_P_IP)) return TCX_NEXT;
  count(0); return bpf_redirect(w->line, 0);
}
/** At the old end of the line, what the machine answers: it enters the old port as if the machine still sat there. */
SEC("tcx/ingress") int old_line(struct __sk_buff *skb) {
  struct where *w = at(); struct seen s; if (!w || skb->protocol != bpf_htons(ETH_P_IP) || !see(skb, ETH_HLEN, 1, &s) || s.source != w->address) return TCX_NEXT;
  headers_first(skb); count(1); return bpf_redirect(w->port, BPF_F_INGRESS);
}
/** At the new end of the line. */
SEC("tcx/ingress") int new_line(struct __sk_buff *skb) {
  struct where *w = at(); struct seen s; if (!w || skb->protocol != bpf_htons(ETH_P_IP) || !see(skb, ETH_HLEN, 0, &s) || s.target != w->address) return TCX_NEXT;
  if (!w->port) { count(2); return TCX_DROP; }
  __u32 way = BY_THE_OLD; bpf_map_update_elem(&ways, &s.flow, &way, BPF_ANY);
  headers_first(skb); skb->mark = FROM_THE_OLD; count(3); return bpf_redirect(w->port, 0);
}
/** What reaches the machine at its new port by the new cluster itself. */
SEC("tcx/egress") int new_port_in(struct __sk_buff *skb) {
  if (skb->mark == FROM_THE_OLD) { skb->mark = 0; return TCX_PASS; }
  struct seen s; if (skb->protocol != bpf_htons(ETH_P_IP) || !see(skb, ETH_HLEN, 0, &s)) return TCX_NEXT;
  __u32 way = BY_THE_NEW; count(4); bpf_map_update_elem(&ways, &s.flow, &way, BPF_ANY); return TCX_NEXT;
}
/** What the machine sends: by the old port when it belongs to something begun there, by the new one otherwise. */
SEC("tcx/ingress") int new_port_out(struct __sk_buff *skb) {
  struct where *w = at(); struct seen s; if (!w || skb->protocol != bpf_htons(ETH_P_IP) || !see(skb, ETH_HLEN, 1, &s) || s.source != w->address) return TCX_NEXT;
  __u32 *known = bpf_map_lookup_elem(&ways, &s.flow), way;
  if (known && !s.opens) way = *known;
  else if (s.flow.protocol == IPPROTO_TCP) way = s.opens ? BY_THE_NEW : BY_THE_OLD;
  else way = w->grace ? BY_THE_OLD : BY_THE_NEW;
  if (!known || *known != way) bpf_map_update_elem(&ways, &s.flow, &way, BPF_ANY);
  if (way == BY_THE_NEW) { count(5); return TCX_NEXT; }
  count(6); return bpf_redirect(w->line, 0);
}
