// MediaRemoteHelper: prints the system's now-playing session as `KEY=value` lines.
//
// macOS 15.4 and later refuse MediaRemote reads from ordinary apps: the framework answers
// "Operation not permitted" and the island's music page stays empty. The system's own
// `/usr/bin/perl` may still read it, so `bridge.pl` loads this library into that process
// and calls `fm_print_now_playing`. See README.md next to this file.
//
// Build (universal, matching the app's minimum system version):
//   clang -fobjc-arc -dynamiclib -framework Foundation -mmacosx-version-min=11.0 \
//     -arch arm64 -arch x86_64 -o MediaRemoteHelper.dylib MediaRemoteHelper.m

#import <Foundation/Foundation.h>
#import <dispatch/dispatch.h>
#import <dlfcn.h>
#include <stdio.h>

typedef void (*MediaRemoteGetInfo)(dispatch_queue_t, void (^)(CFDictionaryRef));
typedef void (*MediaRemoteGetBoolean)(dispatch_queue_t, void (^)(Boolean));
typedef void (*MediaRemoteGetInteger)(dispatch_queue_t, void (^)(int));

static const char *const FRAMEWORK_PATH = "/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";

/// How long the framework may take to answer one read.
static int budget_ms = 900;
/// Whether the cover art is printed too: it is by far the biggest field.
static int with_artwork = 0;

void fm_set_options(int artwork, int budget) {
    with_artwork = artwork != 0;
    if (budget > 0) {
        budget_ms = budget;
    }
}

/// One value, with the escapes the Rust side undoes (`\\`, `\n`, `\r`).
static void print_text(const char *key, id value) {
    NSString *text = nil;
    if ([value isKindOfClass:[NSString class]]) {
        text = value;
    } else if (value != nil) {
        text = [value description];
    }
    printf("%s=", key);
    const char *bytes = text.UTF8String;
    if (bytes != NULL) {
        for (const char *cursor = bytes; *cursor != '\0'; cursor++) {
            switch (*cursor) {
                case '\\': fputs("\\\\", stdout); break;
                case '\n': fputs("\\n", stdout); break;
                case '\r': fputs("\\r", stdout); break;
                default: fputc(*cursor, stdout); break;
            }
        }
    }
    fputc('\n', stdout);
}

static void print_number(const char *key, NSNumber *value) {
    if ([value isKindOfClass:[NSNumber class]]) {
        printf("%s=%.6f\n", key, value.doubleValue);
    } else {
        printf("%s=\n", key);
    }
}

static dispatch_time_t deadline(void) {
    return dispatch_time(DISPATCH_TIME_NOW, (int64_t)budget_ms * NSEC_PER_MSEC);
}

/// The session dictionary, or `nil` when nothing is playing (or the read timed out).
static NSDictionary *read_info(MediaRemoteGetInfo get_info) {
    __block NSDictionary *info = nil;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    get_info(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^(CFDictionaryRef value) {
        if (value != NULL) {
            info = [(__bridge NSDictionary *)value copy];
        }
        dispatch_semaphore_signal(done);
    });
    dispatch_semaphore_wait(done, deadline());
    return info;
}

static int read_boolean(MediaRemoteGetBoolean get_value) {
    __block int value = -1;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    get_value(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^(Boolean answered) {
        value = answered ? 1 : 0;
        dispatch_semaphore_signal(done);
    });
    if (dispatch_semaphore_wait(done, deadline()) != 0) {
        return -1;
    }
    return value;
}

static int read_integer(MediaRemoteGetInteger get_value) {
    __block int value = -1;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    get_value(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^(int answered) {
        value = answered;
        dispatch_semaphore_signal(done);
    });
    if (dispatch_semaphore_wait(done, deadline()) != 0) {
        return -1;
    }
    return value;
}

/// Prints one session. Keys are the framework's own now-playing keys.
void fm_print_now_playing(void) {
    void *framework = dlopen(FRAMEWORK_PATH, RTLD_LAZY);
    if (framework == NULL) {
        printf("STATE=ERROR\nMESSAGE=framework_unavailable\n");
        fflush(stdout);
        return;
    }
    MediaRemoteGetInfo get_info = (MediaRemoteGetInfo)dlsym(framework, "MRMediaRemoteGetNowPlayingInfo");
    if (get_info == NULL) {
        printf("STATE=ERROR\nMESSAGE=framework_unavailable\n");
        fflush(stdout);
        return;
    }
    NSDictionary *info = read_info(get_info);
    if (info == nil) {
        // Either nothing is playing, or the read was refused: the Rust side falls back to
        // the direct read when the framework never answered at all.
        printf("STATE=NOTHING\n");
        fflush(stdout);
        return;
    }

    MediaRemoteGetBoolean get_playing =
        (MediaRemoteGetBoolean)dlsym(framework, "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
    MediaRemoteGetInteger get_pid =
        (MediaRemoteGetInteger)dlsym(framework, "MRMediaRemoteGetNowPlayingApplicationPID");
    int playing = get_playing != NULL ? read_boolean(get_playing) : -1;
    int pid = get_pid != NULL ? read_integer(get_pid) : -1;

    printf("STATE=OK\n");
    print_text("TITLE", info[@"kMRMediaRemoteNowPlayingInfoTitle"]);
    print_text("ARTIST", info[@"kMRMediaRemoteNowPlayingInfoArtist"]);
    print_text("ALBUM", info[@"kMRMediaRemoteNowPlayingInfoAlbum"]);
    print_number("DURATION", info[@"kMRMediaRemoteNowPlayingInfoDuration"]);
    print_number("ELAPSED", info[@"kMRMediaRemoteNowPlayingInfoElapsedTime"]);
    print_number("RATE", info[@"kMRMediaRemoteNowPlayingInfoPlaybackRate"]);
    print_number("SHUFFLE", info[@"kMRMediaRemoteNowPlayingInfoShuffleMode"]);
    print_number("REPEAT", info[@"kMRMediaRemoteNowPlayingInfoRepeatMode"]);
    printf("PLAYING=%d\n", playing);
    printf("PID=%d\n", pid);
    if (with_artwork) {
        NSData *artwork = info[@"kMRMediaRemoteNowPlayingInfoArtworkData"];
        print_text("ARTWORK_MIME", info[@"kMRMediaRemoteNowPlayingInfoArtworkMIMEType"]);
        print_text("ARTWORK", [artwork isKindOfClass:[NSData class]]
                                 ? [artwork base64EncodedStringWithOptions:0]
                                 : nil);
    }
    fflush(stdout);
}
