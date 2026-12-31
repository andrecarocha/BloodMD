// The macOS file calls `std.sys.Fs` has no API for. Paths arrive as UTF-8 without a terminator.
// Metadata that can't be kept is reported on stderr and never stops a save.
#include <CoreFoundation/CoreFoundation.h>
#include <copyfile.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/acl.h>
#include <sys/attr.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/xattr.h>
#include <unistd.h>

// Hidden hides the file in Finder and nodump keeps it out of backups. Immutable and append-only are
// left out because they would block the next save.
enum { KEPT_FLAGS = UF_HIDDEN | UF_NODUMP };

static bool c_path(char out[PATH_MAX], const uint8_t *path, size_t len) {
    if (len >= PATH_MAX || memchr(path, 0, len)) {
        errno = len >= PATH_MAX ? ENAMETOOLONG : EINVAL;
        return false;
    }
    memcpy(out, path, len);
    out[len] = 0;
    return true;
}

static void not_kept(const char *what, const uint8_t *path, size_t len) {
    fprintf(stderr, "bloodmd: could not keep the %s of %.*s: %s\n", what, (int)len, path, strerror(errno));
}

void bloodmd_files_log(const uint8_t *text, size_t len) {
    fprintf(stderr, "bloodmd: %.*s\n", (int)len, text);
}

size_t bloodmd_files_describe(int32_t code, uint8_t *out, size_t cap) {
    strerror_r(code, (char *)out, cap);
    return strnlen((char *)out, cap);
}

// Whether `fd` is on a local disk rather than a network mount. Counts as local if that can't be told.
bool bloodmd_files_is_local(int32_t fd) {
    struct statfs volume;
    return fstatfs(fd, &volume) != 0 || (volume.f_flags & MNT_LOCAL);
}

// The ACL of `fd`, entries marked inherited included, or 0.
static uint64_t read_acl(int fd, const uint8_t *path, size_t len) {
    acl_t acl = acl_get_fd(fd);
    if (!acl && errno != ENOENT) not_kept("ACL", path, len);
    return (uint64_t)acl;
}

// Removes the ACL a new file inherited from its folder and returns it. An inherited deny-delete
// entry would stop the save from renaming the temp file, and a failed save from removing it.
uint64_t bloodmd_files_take_acl(int32_t fd, const uint8_t *path, size_t len) {
    uint64_t inherited = read_acl(fd, path, len);
    if (!inherited) return 0;
    acl_t empty = acl_init(0);
    if (!empty || acl_set_fd(fd, empty) != 0) not_kept("empty ACL", path, len);
    if (empty) acl_free(empty);
    return inherited;
}

void bloodmd_files_free_acl(uint64_t acl) {
    if (acl) acl_free((acl_t)acl);
}

// A `com.apple.TextEncoding` tag describes the old bytes, and saves always write UTF-8.
void bloodmd_files_mark_utf8(int32_t fd, const uint8_t *path, size_t len) {
    static const char utf8[] = "utf-8;134217984";
    if (fsetxattr(fd, "com.apple.TextEncoding", utf8, sizeof utf8 - 1, 0, XATTR_REPLACE) != 0 && errno != ENOATTR)
        not_kept("text encoding", path, len);
}

// Copies the creation date, extended attributes (Finder tags among them), group and mode of the file
// at `path` to `fd`. Returns its ACL, if `with_acl`, and stores the flags to set again after the rename.
// Not COPYFILE_METADATA: it also copies the old modification time. Not COPYFILE_ACL: it drops the
// entries the original inherited from its folder.
uint64_t bloodmd_files_copy_attributes(int32_t fd, const uint8_t *path, size_t len, bool with_acl, uint32_t *flags) {
    *flags = 0;
    char target[PATH_MAX];
    struct stat from, to;
    if (!c_path(target, path, len) || stat(target, &from) != 0) {
        not_kept("attributes", path, len);
        return 0;
    }
    *flags = from.st_flags & KEPT_FLAGS;

    struct attrlist created = { .bitmapcount = ATTR_BIT_MAP_COUNT, .commonattr = ATTR_CMN_CRTIME };
    if (fsetattrlist(fd, &created, &from.st_birthtimespec, sizeof from.st_birthtimespec, 0) != 0)
        not_kept("creation date", path, len);

    uint64_t acl = 0;
    int source = open(target, O_RDONLY | O_CLOEXEC);
    if (source < 0) {
        not_kept("extended attributes and ACL", path, len);
    } else {
        if (fcopyfile(source, fd, NULL, COPYFILE_XATTR) != 0) not_kept("extended attributes", path, len);
        bloodmd_files_mark_utf8(fd, path, len);
        if (with_acl) acl = read_acl(source, path, len);
        close(source);
    }

    // After the attributes, because a read-only mode blocks writing them.
    mode_t mode = from.st_mode & 07777;
    bool same_group = fstat(fd, &to) == 0 && to.st_gid == from.st_gid;
    if (!same_group && fchown(fd, (uid_t)-1, from.st_gid) != 0) {
        not_kept("group", path, len);
        // The new file belongs to a different group, which must not inherit the old group's access.
        mode &= ~(mode_t)070;
    }
    if (fchmod(fd, mode) != 0) not_kept("permissions", path, len);
    return acl;
}

// Runs after the rename. exFAT and FAT32 drop the hidden flag on rename, and a deny-delete entry in
// the ACL would block the rename. Keeps the flags the file already has: the rename gives it the
// original's tracked flag, which holds its document ID.
void bloodmd_files_restore(int32_t fd, const uint8_t *path, size_t len, uint32_t flags, uint64_t acl) {
    struct stat now;
    if (flags && (fstat(fd, &now) != 0 || fchflags(fd, now.st_flags | flags) != 0)) not_kept("flags", path, len);
    if (acl && acl_set_fd(fd, (acl_t)acl) != 0) not_kept("ACL", path, len);
}

// The one path every spelling of an existing file resolves to. Returns its length.
int64_t bloodmd_files_real_path(const uint8_t *path, size_t len, uint8_t *out, size_t cap) {
    char from[PATH_MAX], to[PATH_MAX];
    if (!c_path(from, path, len) || !realpath(from, to)) return -1;
    size_t n = strlen(to);
    if (n > cap) {
        errno = ENAMETOOLONG;
        return -1;
    }
    memcpy(out, to, n);
    return (int64_t)n;
}

// What a volume ignores when it compares two names.
enum { NOTHING = 0, NORMALIZATION = 1, CASE = 2, HFS_CASE = 3 };

// APFS and HFS+ ignore normalization even when they tell case apart.
uint32_t bloodmd_files_ignores(const uint8_t *folder, size_t len) {
    char path[PATH_MAX];
    struct statfs volume;
    if (!c_path(path, folder, len)) return NOTHING;
    const char *kind = statfs(path, &volume) == 0 ? volume.f_fstypename : "";
    bool hfs = strcmp(kind, "hfs") == 0;
    if (pathconf(path, _PC_CASE_SENSITIVE) == 0) return hfs ? HFS_CASE : CASE;
    return hfs || strcmp(kind, "apfs") == 0 ? NORMALIZATION : NOTHING;
}

// The characters case-insensitive HFS+ leaves out when it compares names, measured by Tern on an
// HFS+ disk image over every code point.
static bool hfs_skips(UniChar c) {
    return (c >= 0x200C && c <= 0x200F) || (c >= 0x202A && c <= 0x202E) || (c >= 0x206A && c <= 0x206F) || c == 0xFEFF;
}

// `name` folded the way a volume that ignores `ignores` compares names. Returns its length, or -1.
int64_t bloodmd_files_fold(const uint8_t *name, size_t len, uint32_t ignores, uint8_t *out, size_t cap) {
    CFStringRef given = CFStringCreateWithBytes(NULL, name, (CFIndex)len, kCFStringEncodingUTF8, false);
    if (!given) return -1;
    CFMutableStringRef folded = CFStringCreateMutableCopy(NULL, 0, given);
    CFRelease(given);
    if (!folded) return -1;
    if (ignores == HFS_CASE) {
        for (CFIndex i = CFStringGetLength(folded); i-- > 0;)
            if (hfs_skips(CFStringGetCharacterAtIndex(folded, i))) CFStringDelete(folded, CFRangeMake(i, 1));
    }
    CFStringNormalize(folded, kCFStringNormalizationFormD);
    if (ignores >= CASE) {
        // Folding can leave a decomposed string out of order, so normalize again after it.
        CFStringFold(folded, kCFCompareCaseInsensitive, NULL);
        CFStringNormalize(folded, kCFStringNormalizationFormD);
    }
    CFIndex used = 0, all = CFStringGetLength(folded);
    CFIndex done = CFStringGetBytes(folded, CFRangeMake(0, all), kCFStringEncodingUTF8, 0, false, out, (CFIndex)cap, &used);
    CFRelease(folded);
    return done == all ? used : -1;
}

// A listing that can fail partway and keep what it already gave, which `std.sys.Fs.list` can't.
uint64_t bloodmd_files_open_dir(const uint8_t *path, size_t len, int32_t *error) {
    char dir[PATH_MAX];
    DIR *d = c_path(dir, path, len) ? opendir(dir) : NULL;
    *error = d ? 0 : errno;
    return (uint64_t)d;
}

// The length of the next name, 0 at the end, or -1.
int64_t bloodmd_files_next_entry(uint64_t dir, uint8_t *out, size_t cap) {
    errno = 0;
    struct dirent *entry = readdir((DIR *)dir);
    if (!entry) return errno ? -1 : 0;
    size_t n = entry->d_namlen < cap ? entry->d_namlen : cap;
    memcpy(out, entry->d_name, n);
    return (int64_t)n;
}

void bloodmd_files_close_dir(uint64_t dir) {
    closedir((DIR *)dir);
}
