Name:           bilimusic
Version:        %{release_version}
Release:        1
Summary:        Personal Bilibili audio player
License:        PolyForm-Noncommercial-1.0.0
URL:            https://github.com/theonegis/BiliMusic
AutoReqProv:    yes
%global debug_package %{nil}

%description
A native desktop audio player for personal use and learning.

%install
mkdir -p %{buildroot}
cp -a %{staged_tree}/usr %{buildroot}/
install -D -m 0644 %{staged_tree}/usr/share/doc/bilimusic/copyright %{buildroot}%{_licensedir}/%{name}/LICENSE
install -m 0644 %{staged_tree}/usr/share/doc/bilimusic/xattr-LICENSE-APACHE %{buildroot}%{_licensedir}/%{name}/
install -m 0644 %{staged_tree}/usr/share/doc/bilimusic/xattr-LICENSE-MIT %{buildroot}%{_licensedir}/%{name}/
install -m 0644 %{staged_tree}/usr/share/doc/bilimusic/VIDEO-LICENSES.txt %{buildroot}%{_licensedir}/%{name}/
install -m 0644 %{staged_tree}/usr/share/doc/bilimusic/MEDIA-CONTROLS-LICENSE.txt %{buildroot}%{_licensedir}/%{name}/
install -m 0644 %{staged_tree}/usr/share/doc/bilimusic/LYRIC-CONVERSION-LICENSES.txt %{buildroot}%{_licensedir}/%{name}/
rm -rf %{buildroot}/usr/share/doc/bilimusic

%files
%license %{_licensedir}/%{name}/LICENSE
%license %{_licensedir}/%{name}/xattr-LICENSE-APACHE
%license %{_licensedir}/%{name}/xattr-LICENSE-MIT
%license %{_licensedir}/%{name}/VIDEO-LICENSES.txt
%license %{_licensedir}/%{name}/MEDIA-CONTROLS-LICENSE.txt
%license %{_licensedir}/%{name}/LYRIC-CONVERSION-LICENSES.txt
%{_bindir}/bilimusic-desktop
%{_datadir}/applications/BiliMusic.desktop
%{_datadir}/icons/hicolor/*/apps/BiliMusic.png
