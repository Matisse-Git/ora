/* Opens each libretro core given and calls retro_api_version, the way ora does: the
 * check-cores workflow runs this inside the image's root file system. */
#include <dlfcn.h>
#include <stdio.h>

int main(int argc, char **argv) {
	int bad = 0;
	for (int i = 1; i < argc; i++) {
		void *h = dlopen(argv[i], RTLD_NOW | RTLD_LOCAL);
		if (!h) {
			printf("FAIL %s: %s\n", argv[i], dlerror());
			bad = 1;
			continue;
		}
		unsigned (*v)(void) = (unsigned (*)(void))dlsym(h, "retro_api_version");
		printf("ok   %s: api %u\n", argv[i], v ? v() : 0);
	}
	return bad;
}
