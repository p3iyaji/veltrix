#!/bin/sh
# $1 = admin group (sudo on Debian/Ubuntu, wheel on AlmaLinux)
set -eu
useradd -m -s /bin/bash deploy
echo 'deploy:spike-sudo-pass' | chpasswd
usermod -aG "$1" deploy
# One command allowed without a password, to test `sudo -n` success and failure.
echo 'deploy ALL=(root) NOPASSWD: /usr/bin/id' > /etc/sudoers.d/spike && chmod 0440 /etc/sudoers.d/spike
install -d -m 0700 -o deploy -g deploy /home/deploy/.ssh
install -m 0600 -o deploy -g deploy /tmp/authorized_keys /home/deploy/.ssh/authorized_keys
rm /tmp/authorized_keys /tmp/setup-user.sh
