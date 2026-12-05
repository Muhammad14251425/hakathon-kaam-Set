import { useState } from 'react';
import { Image, Linking, Modal, Pressable, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useColors } from '@/theme/tokens';
import { Icon } from './ui';

/** Storage keys start with the kind ("image/…", "video/…"), and that path is in the presigned URL. */
function isVideo(url: string): boolean {
  return /\/video\//.test(url.split('?')[0] ?? '');
}

/** Thumbnails of the customer's photos/videos. Photos open full screen; videos open the phone's player. */
export function MediaStrip({ urls }: { urls: string[] }) {
  const c = useColors();
  const insets = useSafeAreaInsets();
  const [open, setOpen] = useState<string | null>(null);
  if (!urls.length) return null;

  return (
    <>
      <ScrollView
        horizontal
        showsHorizontalScrollIndicator={false}
        contentContainerClassName="gap-2"
      >
        {urls.map((url, i) =>
          isVideo(url) ? (
            <Pressable
              key={url}
              accessibilityRole="button"
              accessibilityLabel={`Play video ${i + 1}`}
              onPress={() => void Linking.openURL(url)}
              className="h-24 w-24 items-center justify-center rounded-btn bg-ink/80"
            >
              <Icon name="play-circle" size={40} color="#FFFFFF" />
            </Pressable>
          ) : (
            <Pressable
              key={url}
              accessibilityRole="imagebutton"
              accessibilityLabel={`Open photo ${i + 1}`}
              onPress={() => setOpen(url)}
              className="h-24 w-24 overflow-hidden rounded-btn bg-soft"
            >
              <Image source={{ uri: url }} className="h-full w-full" resizeMode="cover" />
            </Pressable>
          ),
        )}
      </ScrollView>

      <Modal visible={!!open} transparent animationType="fade" onRequestClose={() => setOpen(null)}>
        <View className="flex-1 bg-black">
          {open ? (
            <Image
              source={{ uri: open }}
              className="flex-1"
              resizeMode="contain"
              accessibilityLabel="Photo"
            />
          ) : null}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Close photo"
            onPress={() => setOpen(null)}
            className="absolute right-4 h-12 w-12 items-center justify-center rounded-full bg-white/20"
            style={{ top: insets.top + 8 }}
          >
            <Icon name="close" size={26} color={c.scheme === 'dark' ? c.ink : '#FFFFFF'} />
          </Pressable>
        </View>
      </Modal>
    </>
  );
}
