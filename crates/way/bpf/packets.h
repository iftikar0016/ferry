// What the packet programs of a move (way.bpf.c) and of a front (front.bpf.c) share.
#pragma once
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

// One connection: the other side and the two ports.
struct flow { __u32 far; __u16 near_port, far_port; __u8 protocol, pad[3]; };

// Where a packet came from that is handed to a machine's port or taken from it, in its mark.
#define FROM_THE_OLD 0x0fe44901
#define FROM_THE_NEW 0x0fe44902
#define FROM_THE_FRONT 0x0fe44903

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
