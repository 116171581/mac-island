#!/usr/bin/perl
#
# Loads MediaRemoteHelper.dylib into this process (the system's own Perl, which may read
# MediaRemote) and prints one now-playing session as `KEY=value` lines.
#
# Usage: /usr/bin/perl bridge.pl <MediaRemoteHelper.dylib> [--artwork]
#
# The island runs this instead of reading MediaRemote itself, because macOS 15.4 and later
# refuse that read from ordinary apps. See README.md next to this file.
use strict;
use warnings;
use DynaLoader;

my $dylib = shift @ARGV
    or die "usage: bridge.pl <MediaRemoteHelper.dylib> [--artwork]\n";
my $with_artwork = (@ARGV && $ARGV[0] eq '--artwork') ? 1 : 0;

my $handle = DynaLoader::dl_load_file($dylib, 0)
    or die "cannot load $dylib: $!\n";

for my $name ('fm_set_options', 'fm_print_now_playing') {
    my $symbol = DynaLoader::dl_find_symbol($handle, $name)
        or die "symbol $name is missing from $dylib\n";
    DynaLoader::dl_install_xsub("main::$name", $symbol);
}

main::fm_set_options($with_artwork, 900);
main::fm_print_now_playing();
