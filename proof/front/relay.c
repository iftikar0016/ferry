// Carries UDP between a program here and one on another computer, over a way through address translation that is open already
// (meet.py), and keeps that way open. For the test alone: real servers reach each other by their addresses. To end it is to cut
// the line.
//   relay PORT THERE THERE-PORT takes HERE HERE-PORT    what a program sends to HERE goes there, and what comes from there goes to it
//   relay PORT THERE THERE-PORT gives HERE HERE-PORT    what comes from there goes to a program that listens at HERE
//   relay PORT THERE THERE-PORT both HERE HERE-PORT     as `takes`, and when no program here has sent anything for a while, what
//                                                       comes from there goes to one that listens here at the port before that
#include <arpa/inet.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

static struct sockaddr_in at(const char *address, const char *port)
{
	struct sockaddr_in one = { .sin_family = AF_INET, .sin_port = htons(atoi(port)) };
	inet_pton(AF_INET, address, &one.sin_addr);
	return one;
}

static int opened(struct sockaddr_in *here)
{
	int s = socket(AF_INET, SOCK_DGRAM, 0), large = 8 << 20;
	setsockopt(s, SOL_SOCKET, SO_RCVBUFFORCE, &large, sizeof large);
	setsockopt(s, SOL_SOCKET, SO_SNDBUFFORCE, &large, sizeof large);
	if (here && bind(s, (void *)here, sizeof *here)) { perror("bind"); exit(1); }
	return s;
}

int main(int count, char **words)
{
	if (count != 7) return 2;
	struct sockaddr_in any = at("0.0.0.0", words[1]), there = at(words[2], words[3]), here = at(words[5], words[6]), who = here;
	int both_ways = !strcmp(words[4], "both"), takes = both_ways || !strcmp(words[4], "takes");
	int out = opened(&any), in = opened(takes ? &here : NULL), known = !takes || both_ways;
	struct sockaddr_in listens = at("127.0.0.1", words[6]);
	listens.sin_port = htons(atoi(words[6]) - 1);
	static char packet[65536];
	time_t said = 0, heard = 0;
	if (both_ways) who = listens;
	for (;;) {
		struct pollfd both[2] = { { out, POLLIN, 0 }, { in, POLLIN, 0 } };
		poll(both, 2, 1000);
		if (time(NULL) - said >= 3) { said = time(NULL); sendto(out, "", 1, 0, (void *)&there, sizeof there); }
		// Every line of ferry's says something each 5 s.
		if (both_ways && time(NULL) - heard > 12) who = listens;
		for (int i = 0; i < 64 && both[0].revents; i++) {
			ssize_t size = recv(out, packet, sizeof packet, MSG_DONTWAIT);
			if (size < 0) break;
			if (size > 1 && known) sendto(in, packet, size, 0, (void *)&who, sizeof who);
		}
		for (int i = 0; i < 64 && both[1].revents; i++) {
			struct sockaddr_in from;
			socklen_t length = sizeof from;
			ssize_t size = recvfrom(in, packet, sizeof packet, MSG_DONTWAIT, (void *)&from, &length);
			if (size < 0) break;
			if (takes) { who = from; known = 1; heard = time(NULL); }
			sendto(out, packet, size, 0, (void *)&there, sizeof there);
		}
	}
}
