%global debug_package %{nil}
%{!?rfver:%global rfver 0.7.0}

Name:           moon-explorer
Version:        %{rfver}
Release:        1%{?dist}
Summary:        A fast file manager, calmly under the moon
License:        MIT
URL:            https://github.com/Luna-OS/Moon-Explorer
Source0:        moon-explorer
Source1:        directlook
Source2:        moon-explorer.desktop
Source3:        moon-explorer.png
Source4:        moon-explorer.svg
Source5:        copyright
Source6:        7zz
Source7:        7-Zip-License.txt

# The binaries are built beforehand for the machine that runs rpmbuild, so the package takes its architecture (issue 3943)
ExclusiveArch:  x86_64 aarch64
# Loaded at run time, so rpm does not find them by itself: the Vulkan loader and Wayland/EGL for drawing,
# and a font (with none at all the window cannot start). File and font() names work on Fedora and openSUSE.
Requires:       libvulkan.so.1()(64bit)
Requires:       libwayland-client.so.0()(64bit)
Requires:       libwayland-egl.so.1()(64bit)
Requires:       libEGL.so.1()(64bit)
Requires:       fontconfig
Requires:       font(dejavusans)
Recommends:     (mesa-vulkan-drivers or libvulkan_intel or libvulkan_radeon or libvulkan_lvp)
Recommends:     /usr/bin/gio
Recommends:     /usr/bin/xdg-open

%description
Moon Explorer is a file manager that never waits on the disk: tabs, dual panes,
archives that open like folders and previews.
Based on rustyfiles by Özer Güzel (MIT). Windows-only integrations are left out.

%prep
%build

%install
rm -rf %{buildroot}
install -d %{buildroot}%{_bindir}
install -m 0755 %{SOURCE0} %{buildroot}%{_bindir}/moon-explorer
install -m 0755 %{SOURCE1} %{buildroot}%{_bindir}/directlook
install -d %{buildroot}%{_datadir}/applications
install -m 0644 %{SOURCE2} %{buildroot}%{_datadir}/applications/moon-explorer.desktop
install -d %{buildroot}%{_datadir}/icons/hicolor/256x256/apps
install -m 0644 %{SOURCE3} %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/moon-explorer.png
install -d %{buildroot}%{_datadir}/icons/hicolor/scalable/apps
install -m 0644 %{SOURCE4} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/moon-explorer.svg
install -d %{buildroot}%{_datadir}/doc/moon-explorer
install -m 0644 %{SOURCE5} %{buildroot}%{_datadir}/doc/moon-explorer/copyright
install -m 0644 %{SOURCE7} %{buildroot}%{_datadir}/doc/moon-explorer/7-Zip-License.txt
install -d %{buildroot}/usr/lib/moon-explorer
install -m 0755 %{SOURCE6} %{buildroot}/usr/lib/moon-explorer/7zz

%files
%{_bindir}/moon-explorer
%{_bindir}/directlook
%{_datadir}/applications/moon-explorer.desktop
%{_datadir}/icons/hicolor/256x256/apps/moon-explorer.png
%{_datadir}/icons/hicolor/scalable/apps/moon-explorer.svg
%{_datadir}/doc/moon-explorer/copyright
%{_datadir}/doc/moon-explorer/7-Zip-License.txt
/usr/lib/moon-explorer/7zz

%changelog
* Tue Dec 22 2026 Luna-OS <Luna-OS@users.noreply.github.com> - 0.7.0-1
- Initial Linux RPM package
