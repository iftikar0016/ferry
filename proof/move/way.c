// way old LINE PORT ADDRESS OBJECT | way new LINE PREFIX ADDRESS OBJECT: puts the programs of way.bpf.c first at their places and
// stays. `new` waits for the machine's port: a device whose name begins with PREFIX and that was not there before.
#include <bpf/bpf.h>
#include <bpf/libbpf.h>
#include <arpa/inet.h>
#include <dirent.h>
#include <net/if.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
struct where { __u32 line, port, address, grace; };
static struct bpf_object *all; static volatile int over;
static void stop(int s) { over = 1; }
static void hang(const char *name, int device) {
  struct bpf_program *p = bpf_object__find_program_by_name(all, name); LIBBPF_OPTS(bpf_tcx_opts, first, .flags = BPF_F_BEFORE);
  struct bpf_link *l = bpf_program__attach_tcx(p, device, &first); printf("%s at %d: %s\n", name, device, l ? "there" : "NOT THERE"); if (!l) exit(1); fflush(stdout);
}
/** What virtax's own programs have dropped so far, by their number for the reason. */
static int drops(void) {
  __u32 id = 0; int cpus = libbpf_num_possible_cpus(); static __u64 each[1024];
  while (!bpf_map_get_next_id(id, &id)) {
    int fd = bpf_map_get_fd_by_id(id); struct bpf_map_info is = {}; __u32 size = sizeof is; if (fd < 0) continue;
    if (!bpf_map_get_info_by_fd(fd, &is, &size) && !strcmp(is.name, "VIRTAX_DROPS")) { printf("virtax's drops, reason:count"); for (__u32 k = 0; k < 32; k++) { __u64 sum = 0; if (bpf_map_lookup_elem(fd, &k, each)) continue; for (int c = 0; c < cpus; c++) sum += each[c]; if (sum) printf(" %u:%llu", k, sum); } printf("\n"); }
    close(fd);
  } return 0;
}
int main(int n, char **v) {
  if (!strcmp(v[1], "drops")) return drops();
  int old = !strcmp(v[1], "old"); struct where w = { .line = if_nametoindex(v[2]), .grace = 1 }; __u32 zero = 0; char seen[8192] = " ";
  inet_pton(AF_INET, v[4], &w.address);
  all = bpf_object__open_file(v[5], NULL); if (!all || bpf_object__load(all)) return 1;
  int place = bpf_object__find_map_fd_by_name(all, "place"), counts = bpf_object__find_map_fd_by_name(all, "counts"); signal(SIGTERM, stop); signal(SIGINT, stop);
  if (old) { w.port = if_nametoindex(v[3]); bpf_map_update_elem(place, &zero, &w, 0); hang("old_line", w.line); hang("old_port", w.port); while (!over) pause(); }
  else {
    bpf_map_update_elem(place, &zero, &w, 0); hang("new_line", w.line);
    for (int first = 1; !over; first = 0) {
      DIR *d = opendir("/sys/class/net"); struct dirent *e;
      while ((e = readdir(d))) { char is[64]; snprintf(is, sizeof is, " %.40s ", e->d_name); if (strncmp(e->d_name, v[3], strlen(v[3])) || !strncmp(e->d_name, "vxn-", 4) || strstr(seen, is)) continue; strcat(seen, is); if (first) continue;
        int port = if_nametoindex(e->d_name); if (!port) continue; hang("new_port_in", port); hang("new_port_out", port); w.port = port; bpf_map_update_elem(place, &zero, &w, 0); printf("port %s\n", e->d_name); fflush(stdout); }
      closedir(d); usleep(500);
    }
  }
  const char *what[] = { "sent after the machine", "answers through the old port", "came before the port was there", "came by the old place", "came by the new place", "sent by the new place", "sent back by the old place" };
  for (__u32 i = 0; i < 7; i++) { __u64 c = 0; bpf_map_lookup_elem(counts, &i, &c); if (c) printf("%s: %llu\n", what[i], c); } return 0;
}
