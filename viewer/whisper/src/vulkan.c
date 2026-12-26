// Stands between whisper.cpp and Vulkan, so that the program also starts on computers without it.
//
// whisper.cpp wants the Vulkan loader to be linked, and then the operating system refuses to start
// the program if there is none. But it calls only three of its functions by name and asks the first
// one for all others. They are defined here and look for the real ones while running. If a new
// whisper.cpp calls more of them, the build in release.yml fails.
#include <stdint.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
#define CALL __stdcall
#define HIDDEN
#else
#include <dlfcn.h>
#include <pthread.h>
#define CALL
// The real loader must not end up here when it calls itself.
#define HIDDEN __attribute__((visibility("hidden")))
#endif

typedef void (CALL *function)(void);
typedef function (CALL *get_proc)(void *instance, const char *name);
typedef void (CALL *copy_buffer)(void *commands, uint64_t from, uint64_t to, uint32_t count, const void *regions);

typedef void (CALL *get_features)(void *device, void *features);

static get_proc real_get;
static copy_buffer real_copy;
static get_features real_features;

// It is loaded once and stays until the program ends.
#ifdef _WIN32
static BOOL CALLBACK load(PINIT_ONCE once, PVOID parameter, PVOID *context) {
    HMODULE loader = LoadLibraryExA("vulkan-1.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    (void)once, (void)parameter, (void)context;
    if (loader) {
        real_get = (get_proc)GetProcAddress(loader, "vkGetInstanceProcAddr");
        real_copy = (copy_buffer)GetProcAddress(loader, "vkCmdCopyBuffer");
        real_features = (get_features)GetProcAddress(loader, "vkGetPhysicalDeviceFeatures2");
    }
    return TRUE;
}

static void find(void) {
    static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
    InitOnceExecuteOnce(&once, load, NULL, NULL);
}
#else
static void load(void) {
    void *loader = dlopen("libvulkan.so.1", RTLD_NOW | RTLD_LOCAL);
    if (loader) {
        real_get = (get_proc)dlsym(loader, "vkGetInstanceProcAddr");
        real_copy = (copy_buffer)dlsym(loader, "vkCmdCopyBuffer");
        real_features = (get_features)dlsym(loader, "vkGetPhysicalDeviceFeatures2");
    }
}

static void find(void) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, load);
}
#endif

// Says "Vulkan 1.0", which whisper.cpp takes as "no usable graphics card".
static int32_t CALL too_old(uint32_t *version) {
    *version = 1u << 22;
    return 0;
}

HIDDEN function CALL vkGetInstanceProcAddr(void *instance, const char *name) {
    function found;
    find();
    found = real_get && real_copy && real_features ? real_get(instance, name) : NULL;
    if (!found && !strcmp(name, "vkEnumerateInstanceVersion")) return (function)too_old;
    return found;
}

HIDDEN void CALL vkCmdCopyBuffer(void *commands, uint64_t from, uint64_t to, uint32_t count, const void *regions) {
    real_copy(commands, from, to, count, regions);
}

HIDDEN void CALL vkGetPhysicalDeviceFeatures2(void *device, void *features) {
    real_features(device, features);
}
