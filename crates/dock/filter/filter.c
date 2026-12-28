// Stands between virtax's monitor and KVM, in the monitor's own process, and lets a machine see only what nearly every
// server of the last years has. A running machine can go on only where everything is that it was shown when it started,
// so the less it is shown, the further it can travel. The monitor itself is virtax's own, unchanged: this is loaded
// with it (LD_PRELOAD), for the one machine `ferry ready` starts.
//
// What is left is x86-64-v3 and a little more, as both an Intel Cascade Lake and an AMD Zen 3 have it. Left out are
// AVX-512, which is on few, and everything that hosts in clouds hide or show at will, such as the switches against
// side channels.
//
// Built without a C library, so that it fits whichever one the monitor has. Built with FERRY_ASKS it is a part of ferry
// itself and only says what such a machine would see (src/ready.rs).

typedef unsigned int u32;
typedef unsigned long u64;

#define KVM_GET_MSR_INDEX_LIST 0xc004ae02ul
#define KVM_GET_SUPPORTED_CPUID 0xc008ae05ul

struct leaf {
	u32 function, index, flags, eax, ebx, ecx, edx, padding[3];
};
struct leaves {
	u32 count, padding;
	struct leaf leaf[];
};
struct msrs {
	u32 count, index[];
};

#ifndef FERRY_ASKS
extern int *__errno_location(void);

static long call(long fd, unsigned long request, void *argument)
{
	long answer;

	__asm__ volatile("syscall" : "=a"(answer) : "0"(16l), "D"(fd), "S"(request), "d"(argument)
			 : "rcx", "r11", "memory");
	return answer;
}
#endif

#define BIT(n) (1u << (n))

static const char model[48] = "x86-64-v3 (made ready to travel by ferry)";

static u32 word(const char *text)
{
	const unsigned char *of = (const unsigned char *)text;

	return of[0] | of[1] << 8 | of[2] << 16 | (u32)of[3] << 24;
}

// Leaves the leaf as far as a machine may see it; false when it may not see it at all.
static int seen(struct leaf *l)
{
	u32 part;

	switch (l->function) {
	case 0:
		if (l->eax > 0xd)
			l->eax = 0xd;
		return 1;
	case 1:
		// sse3 pclmul ssse3 fma cx16 pcid sse4.1 sse4.2 x2apic movbe popcnt deadline aes xsave osxsave avx f16c rdrand kvm
		l->ecx &= BIT(0) | BIT(1) | BIT(9) | BIT(12) | BIT(13) | BIT(17) | BIT(19) | BIT(20) | BIT(21) | BIT(22) |
			  BIT(23) | BIT(24) | BIT(25) | BIT(26) | BIT(27) | BIT(28) | BIT(29) | BIT(30) | BIT(31);
		// All of the first Pentiums' to sse2, but for the few that only Intel has.
		l->edx &= 0x07fbfbff & ~(BIT(18) | BIT(21) | BIT(22));
		return 1;
	case 2: case 4: case 0xb:
		return 1;
	case 6:
		// The timer goes on in every sleep.
		l->eax &= BIT(2);
		l->ebx = l->ecx = l->edx = 0;
		return 1;
	case 7:
		if (l->index)
			return 0;
		l->eax = 0;
		// fsgsbase tsc_adjust bmi1 avx2 smep bmi2 invpcid rdseed adx smap clflushopt clwb. Not erms, which only says that
		// one way to copy is fast: Google hides it on AMD's processors, and virtax refuses what is hidden.
		l->ebx &= BIT(0) | BIT(1) | BIT(3) | BIT(5) | BIT(7) | BIT(8) | BIT(10) | BIT(18) | BIT(19) | BIT(20) |
			  BIT(23) | BIT(24);
		l->ecx = l->edx = 0;
		return 1;
	case 0xd:
		// The state of x87, sse and avx, which lies the same everywhere, and the ways to save it.
		if (l->index > 2)
			return 0;
		if (l->index == 0) {
			l->eax &= 7;
			l->ebx = l->ecx = 832;
			l->edx = 0;
		}
		if (l->index == 1) {
			l->eax &= 15;
			l->ecx = l->edx = 0;
		}
		return 1;
	case 0x40000000: case 0x40000001:
		return 1;
	case 0x80000000:
		l->eax = 0x80000008;
		return 1;
	case 0x80000001:
		// lahf abm 3dnowprefetch; syscall nx 1g-pages rdtscp long mode
		l->ecx &= BIT(0) | BIT(5) | BIT(8);
		l->edx &= BIT(11) | BIT(20) | BIT(26) | BIT(27) | BIT(29);
		return 1;
	case 0x80000002: case 0x80000003: case 0x80000004:
		part = (l->function - 0x80000002) * 16;
		l->eax = word(model + part);
		l->ebx = word(model + part + 4);
		l->ecx = word(model + part + 8);
		l->edx = word(model + part + 12);
		return 1;
	case 0x80000005: case 0x80000006:
		return 1;
	case 0x80000007:
		l->eax = l->ebx = l->ecx = 0;
		l->edx &= BIT(8);
		return 1;
	case 0x80000008:
		// 46 bits of memory addresses, or as many as there are.
		if ((l->eax & 0xff) > 46)
			l->eax = (l->eax & ~0xffu) | 46;
		l->eax &= 0xffff;
		l->ebx = l->ecx = l->edx = 0;
		return 1;
	}
	return 0;
}

#ifdef FERRY_ASKS
int ferry_seen(struct leaf *leaf)
{
	return seen(leaf);
}
#else
// The registers a machine that sees no more than the above can reach, and whose state has to travel with it.
static int kept(u32 msr)
{
	switch (msr) {
	case 0x10: case 0x11: case 0x12: case 0x3b: case 0x174: case 0x175: case 0x176: case 0x17a: case 0x17b:
	case 0x1a0: case 0x277: case 0x6e0:
		return 1;
	}
	return (msr >= 0x4b564d00 && msr <= 0x4b564d07) || (msr >= 0xc0000081 && msr <= 0xc0000084) ||
	       msr == 0xc0000102 || msr == 0xc0000103;
}

int ioctl(int fd, unsigned long request, void *argument)
{
	long answer = call(fd, request, argument);
	u32 from, to = 0;

	if (answer < 0 && answer > -4096) {
		*__errno_location() = (int)-answer;
		return -1;
	}
	if ((u32)request == (u32)KVM_GET_SUPPORTED_CPUID) {
		struct leaves *all = argument;

		for (from = 0; from < all->count; from++)
			if (seen(&all->leaf[from]))
				all->leaf[to++] = all->leaf[from];
		all->count = to;
	}
	if ((u32)request == (u32)KVM_GET_MSR_INDEX_LIST) {
		struct msrs *all = argument;

		for (from = 0; from < all->count; from++)
			if (kept(all->index[from]))
				all->index[to++] = all->index[from];
		all->count = to;
	}
	return (int)answer;
}
#endif
