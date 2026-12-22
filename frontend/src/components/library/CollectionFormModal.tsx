import { useEffect, useId, useState, type FormEvent } from 'react';
import { Modal } from '@/components/ui/Modal';
import { Button } from '@/components/ui/Button';
import { Field, TextInput } from '@/components/ui/Field';
import type { CollectionFormValues } from './types';

export function CollectionFormModal({
  open,
  onClose,
  title,
  description,
  submitLabel,
  initialName = '',
  initialDescription = '',
  pending = false,
  onSubmit,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  submitLabel: string;
  initialName?: string;
  initialDescription?: string;
  pending?: boolean;
  onSubmit: (values: CollectionFormValues) => void;
}) {
  const formId = useId();
  const descriptionId = useId();
  const [name, setName] = useState(initialName);
  const [about, setAbout] = useState(initialDescription);
  const [errors, setErrors] = useState<{ name?: string; description?: string }>({});

  useEffect(() => {
    if (!open) return;
    setName(initialName);
    setAbout(initialDescription);
    setErrors({});
  }, [open, initialName, initialDescription]);

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const trimmedName = name.trim();
    const trimmedDescription = about.trim();
    const nextErrors: { name?: string; description?: string } = {};
    if (!trimmedName) nextErrors.name = 'Give your collection a name.';
    else if (trimmedName.length > 80) nextErrors.name = 'Name must be 80 characters or fewer.';
    if (trimmedDescription.length > 400) nextErrors.description = 'Description must be 400 characters or fewer.';
    setErrors(nextErrors);
    if (nextErrors.name || nextErrors.description) return;
    onSubmit({ name: trimmedName, description: trimmedDescription || null });
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      description={description}
      size="sm"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={pending}>
            Cancel
          </Button>
          <Button type="submit" form={formId} variant="primary" loading={pending}>
            {submitLabel}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4" noValidate>
        <TextInput
          label="Name"
          value={name}
          onChange={(event) => {
            setName(event.target.value);
            if (errors.name) setErrors((prev) => ({ ...prev, name: undefined }));
          }}
          placeholder="Weekend noir"
          hint={`${name.length}/80 characters`}
          error={errors.name}
        />
        <Field label="Description" htmlFor={descriptionId} hint={`${about.length}/400 characters`}>
          <textarea
            id={descriptionId}
            value={about}
            onChange={(event) => {
              setAbout(event.target.value);
              if (errors.description) setErrors((prev) => ({ ...prev, description: undefined }));
            }}
            rows={4}
            placeholder="What ties these titles together?"
            className="input-base min-h-[100px] resize-y"
          />
        </Field>
        {errors.description ? <p className="-mt-2 text-xs text-[#ff6b72]">{errors.description}</p> : null}
      </form>
    </Modal>
  );
}
