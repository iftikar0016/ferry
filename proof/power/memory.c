// memory SECONDS MIB [FILE MIB]: is what lies in memory still what was written there? Fills it with numbers of which each says where
// it belongs and when it was written, and reads all of it again and again: what one processor wrote is read by another. The FILE is
// written once and then read by way of the memory the kernel keeps files in, where programs lie as well.
//   gcc -O2 -static -pthread -o memory memory.c     with BREAK=1 it spoils a word itself after two seconds, and has to notice
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

typedef uint64_t u64;
#define WORDS 512
static u64 pages, file_pages, passes, *mem, *file;
static uint32_t *written; // which pass wrote a page last
static int threads, over;
static u64 wrong;
static pthread_barrier_t meet;
static pthread_mutex_t say = PTHREAD_MUTEX_INITIALIZER;

static double now(clockid_t c) { struct timespec t; clock_gettime(c, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static u64 number(u64 page, u64 word, u64 pass) { return 0xa7ull << 56 | word << 47 | page << 24 | (pass & 0xffffff); }

static void is_wrong(const char *where, volatile u64 *at, u64 page, u64 word, u64 pass) {
	u64 got = at[word], want = number(page, word, pass), many = 0;
	for (int i = 0; i < WORDS; i++) many += at[i] != number(page, i, pass);
	usleep(50000);
	int healed = at[word] == want;
	pthread_mutex_lock(&say);
	if (wrong++ < 40) {
		printf("WRONG at %.3f (up %.3f): %s page %llu word %llu, %llu words of it: ", now(CLOCK_REALTIME), now(CLOCK_BOOTTIME), where, (unsigned long long)page, (unsigned long long)word, (unsigned long long)many);
		if (got >> 56 == 0xa7) printf("is that of page %llu word %llu of pass %llu", (unsigned long long)(got >> 24 & 0x7fffff), (unsigned long long)(got >> 47 & 511), (unsigned long long)(got & 0xffffff));
		else printf("is %016llx", (unsigned long long)got);
		printf(", should be of pass %llu, %s 50 ms later\n", (unsigned long long)pass, healed ? "right" : "still wrong"); fflush(stdout);
	}
	pthread_mutex_unlock(&say);
}
static void look(const char *where, volatile u64 *at, u64 page, u64 pass) {
	for (u64 i = 0; i < WORDS; i++) if (at[i] != number(page, i, pass)) { is_wrong(where, at, page, i, pass); return; }
}
static void write_page(u64 page, u64 pass) {
	u64 *at = mem + page * WORDS;
	for (u64 i = 0; i < WORDS; i++) at[i] = number(page, i, pass);
	written[page] = pass;
}
static void *run(void *arg) {
	u64 me = (u64)arg; cpu_set_t s; CPU_ZERO(&s); CPU_SET(me, &s); sched_setaffinity(0, sizeof s, &s);
	for (u64 pass = 1;; pass++) {
		// A fourth of the pages is written anew, a different one each time. The rest has to stay as it is.
		for (u64 p = me; p < pages; p += threads) if (p / threads % 4 == pass % 4) write_page(p, pass);
		pthread_barrier_wait(&meet);
		for (u64 p = (me + 1) % threads; p < pages; p += threads) look("memory", mem + p * WORDS, p, written[p]);
		for (u64 p = me; p < file_pages; p += threads) look("file", file + p * WORDS, p, 0);
		pthread_barrier_wait(&meet);
		if (!me) { passes = pass; if (over) over = 2; }
		pthread_barrier_wait(&meet);
		if (over == 2) return NULL;
	}
}
int main(int argc, char **argv) {
	double end = now(CLOCK_BOOTTIME) + atof(argv[1]), said = 0; pages = strtoull(argv[2], NULL, 10) * 256; threads = sysconf(_SC_NPROCESSORS_ONLN);
	mem = mmap(NULL, pages * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); written = calloc(pages, 4);
	if (mem == MAP_FAILED || !written) { perror("memory"); return 2; }
	for (u64 p = 0; p < pages; p++) write_page(p, 0);
	if (argc > 4) {
		int f = open(argv[3], O_RDWR | O_CREAT | O_TRUNC, 0600); u64 page[WORDS]; file_pages = strtoull(argv[4], NULL, 10) * 256;
		for (u64 p = 0; p < file_pages; p++) { for (u64 i = 0; i < WORDS; i++) page[i] = number(p, i, 0); if (write(f, page, 4096) != 4096) { perror("file"); return 2; } }
		fsync(f); file = mmap(NULL, file_pages * 4096, PROT_READ, MAP_SHARED, f, 0);
		if (file == MAP_FAILED) { perror("file"); return 2; }
	}
	pthread_barrier_init(&meet, NULL, threads); pthread_t t[threads];
	for (int i = 0; i < threads; i++) pthread_create(&t[i], NULL, run, (void *)(u64)i);
	double spoil = getenv("BREAK") ? now(CLOCK_BOOTTIME) + 2 : 0;
	while (now(CLOCK_BOOTTIME) < end) {
		usleep(200000);
		if (spoil && now(CLOCK_BOOTTIME) > spoil) { spoil = 0; mem[7 * WORDS + 5] = number(9, 5, 0); }
		if (now(CLOCK_BOOTTIME) - said > 5) { said = now(CLOCK_BOOTTIME); printf("read %llu times, %llu pages wrong, up %.1f\n", (unsigned long long)passes, (unsigned long long)wrong, said); fflush(stdout); }
	}
	over = 1; for (int i = 0; i < threads; i++) pthread_join(t[i], NULL);
	printf("read %llu times, %llu pages wrong, at the end\n", (unsigned long long)passes, (unsigned long long)wrong); return wrong != 0;
}
