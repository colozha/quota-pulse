# Private distribution package for Fedora 44; vendored, locked Rust dependencies.
%global debug_package %{nil}
Name:           quota-pulse
Version:        0.1.0
Release:        %{?quota_release}%{!?quota_release:3}%{?dist}
Summary:        Codex quota monitor for the Linux desktop
License:        MIT AND Unicode-3.0 AND Unlicense AND (Apache-2.0 WITH LLVM-exception)
Source0:        %{name}-%{version}.tar.gz
BuildRequires:  cargo
BuildRequires:  rust >= 1.85
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4)
BuildRequires:  systemd-rpm-macros
BuildRequires:  librsvg2-tools
BuildRequires:  desktop-file-utils
BuildRequires:  python3
Requires:       gtk4
Requires:       systemd
Requires:       xdg-utils
Requires:       hicolor-icon-theme
%{?systemd_requires}

%description
Quota Pulse displays remaining Codex, Claude Code, and Antigravity quotas in a
native GTK panel and system tray. Provider sessions use separately installed CLIs.
Automatic startup can be enabled in Settings. Login sessions are retained
when the application closes or the package is removed.

%prep
%autosetup

%build
export CARGO_HOME="$PWD/.cargo-home"
export CARGO_BUILD_JOBS=2
# Preserve Fedora hardening while honoring this size-optimized application profile.
export RUSTFLAGS="$RUSTFLAGS -Copt-level=z -Cdebuginfo=0 -Cstrip=symbols"
cargo build --release --frozen --offline --bins
for size in 32 48 64 128 256 512; do
    mkdir -p assets/icons/${size}x${size}
    rsvg-convert -w "$size" -h "$size" assets/icons/org.quotapulse.Panel.svg -o assets/icons/${size}x${size}/org.quotapulse.Panel.png
done

%check
export CARGO_BUILD_JOBS=2
# Preserve Fedora hardening while honoring this size-optimized application profile.
export RUSTFLAGS="$RUSTFLAGS -Copt-level=z -Cdebuginfo=0 -Cstrip=symbols"
cargo test --release --frozen --offline --lib --test core --test provider
# Desktop tests require a graphical session; validated separately.
desktop-file-validate packaging/org.quotapulse.Panel.desktop

%install
mkdir -p %{buildroot}%{_licensedir}/%{name}
cp -a LICENSE THIRD_PARTY_LICENSES %{buildroot}%{_licensedir}/%{name}/
# Retain every upstream notice, sharing identical contents through hardlinks.
python3 - %{buildroot}%{_licensedir}/%{name} <<'PYTHON'
import hashlib, os, pathlib, sys
seen = {}
for path in pathlib.Path(sys.argv[1]).rglob('*'):
    if path.is_file():
        digest = hashlib.sha256(path.read_bytes()).digest()
        if digest in seen:
            path.unlink()
            os.link(seen[digest], path)
        else:
            seen[digest] = path
PYTHON
install -Dm755 target/release/quota-pulse %{buildroot}%{_bindir}/quota-pulse
install -Dm755 target/release/quota-pulse-panel %{buildroot}%{_bindir}/quota-pulse-panel
install -Dm644 packaging/rpm/quota-pulse.service %{buildroot}%{_userunitdir}/quota-pulse.service
install -Dm644 packaging/rpm/90-quota-pulse.preset %{buildroot}%{_userpresetdir}/90-quota-pulse.preset
install -Dm644 packaging/org.quotapulse.Panel.desktop %{buildroot}%{_datadir}/applications/org.quotapulse.Panel.desktop
install -Dm644 assets/icons/org.quotapulse.Panel.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/org.quotapulse.Panel.svg
install -Dm644 assets/icons/org.quotapulse.Panel-symbolic.svg %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/org.quotapulse.Panel-symbolic.svg
for size in 32 48 64 128 256 512; do
    install -Dm644 assets/icons/${size}x${size}/org.quotapulse.Panel.png %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/org.quotapulse.Panel.png
done

%post
%systemd_user_post quota-pulse.service

%preun
%systemd_user_preun quota-pulse.service

%postun
%systemd_user_postun_with_restart quota-pulse.service

%posttrans
%systemd_user_posttrans_with_restart quota-pulse.service

%files
%dir %{_licensedir}/%{name}
%license %{_licensedir}/%{name}/LICENSE
%license %{_licensedir}/%{name}/THIRD_PARTY_LICENSES
%doc README.md packaging/RPM.md
%{_bindir}/quota-pulse
%{_bindir}/quota-pulse-panel
%{_userunitdir}/quota-pulse.service
%{_userpresetdir}/90-quota-pulse.preset
%{_datadir}/applications/org.quotapulse.Panel.desktop
%{_datadir}/icons/hicolor/*/apps/org.quotapulse.Panel*

%changelog
* Sun Oct 04 2026 Quota Pulse maintainers - 0.1.0-3
- Improve tray readability, compact account header, reset dates, and collapsible settings.

* Sun Oct 04 2026 Quota Pulse maintainers - 0.1.0-2
- Automatically discover Codex in PATH, user installations, and NVM.

* Sun Oct 04 2026 Quota Pulse maintainers - 0.1.0-1
- Initial Fedora 44 package with desktop icon, settings, and local migration.
